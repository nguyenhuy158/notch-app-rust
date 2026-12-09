import St from 'gi://St';
import {getInputSourceManager} from 'resource:///org/gnome/shell/ui/status/keyboard.js';
import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Gio from 'gi://Gio';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {getPointerWatcher} from 'resource:///org/gnome/shell/ui/pointerWatcher.js';

const EDGE_LIGHT_TITLE = 'Notch Edge Light';
const PANEL_TITLE = 'Notch';
const APP_ID = 'io.github.nguyenhuy158.Notch';
const ACTION_PATH = '/io/github/nguyenhuy158/Notch';
const PLACEMENT = 'display-placement';
const POINTER = 'pointer';
const INPUT_SOURCE = 'input-source-selected';
const INPUT_TYPE = '(bs)';
const PINNED = 'pinned';
const PANEL_HEIGHT = 'gnome-panel-height';
const FULLSCREEN = 'display-fullscreen';
const SELECT = 'display-select';
const SLOT_FULL = 'display-slot-fullscreen';
const SLOT_TITLE = 'Notch Display ';
const ALL = 'all:';
const ALL_PINNED = 'all-pinned:';

function slotIndex(window) {
    const title = window.get_title() ?? '';
    if (!title.startsWith(SLOT_TITLE))
        return null;
    const index = Number(title.slice(SLOT_TITLE.length));
    return Number.isInteger(index) && index >= 0 ? index : null;
}
const INT32 = 'i';
const COLLAPSED_HEIGHT = 32;
const DEFAULT_NOTCH_WIDTH = 184;
const CONTOUR_OVERHANG = 6;
const WATCH_INTERVAL_MS = 250;

export default class NotchPlacement extends Extension {
    enable() {
        this.windows = new Map();
        if (!Meta.is_wayland_compositor())
            return;
        this.inputs = getInputSourceManager();
        this.inputChanges = this.inputs.connect('sources-changed', () => this.watchInputSources());
        this.watchInputSources();
        this.overviewIds = ['showing', 'hidden'].map(signal => Main.overview.connect(signal, () => this.refresh()));
        this.panelId = Main.layoutManager.panelBox.connect('notify::visible', () => this.refresh());
        this.fullscreenId = global.display.connect('in-fullscreen-changed', () => this.refresh());
        this.mapId = global.window_manager.connect('map', (_, actor) => this.track(actor.meta_window));
        this.layoutId = global.display.connect('workareas-changed', () => this.refresh());
        for (const actor of global.get_window_actors())
            this.track(actor.meta_window);
        this.refresh();
    }

    watchInputSources() {
        this.inputSignals?.forEach(([source, id]) => source.disconnect(id));
        this.inputSignals = Object.values(this.inputs.inputSources).map(source =>
            [source, source.connect('activate', (_, interactive) => {
                if (interactive)
                    this.publishInput(source.id, false);
            })]);
    }

    publishInput(id, baseline) {
        if (id && this.actions?.has_action(INPUT_SOURCE))
            this.actions.activate_action(INPUT_SOURCE, new GLib.Variant(INPUT_TYPE, [baseline, id]));
    }

    setOwner(owner) {
        if (owner === this.owner)
            return;
        this.actionIds?.forEach(id => this.actions.disconnect(id));
        this.panelHeight = null;
        this.fullscreen = null;
        this.slotFullscreen = new Map();
        this.owner = owner;
        this.actions = owner ? Gio.DBusActionGroup.get(Gio.DBus.session, owner, ACTION_PATH) : null;
        this.actionIds = this.actions ? ['action-added', 'action-removed', 'action-state-changed'].map(signal =>
            this.actions.connect(signal, (_, name) => {
                if (signal === 'action-added' && name === INPUT_SOURCE)
                    this.publishInput(this.inputs.currentSource?.id, true);
                if (name === PLACEMENT || name === PANEL_HEIGHT || name === FULLSCREEN || name === SELECT || name === SLOT_FULL)
                    this.refresh();
            })) : [];
    }

    refresh() {
        const mode = this.actions?.get_action_state(PLACEMENT)?.deepUnpack();
        const primary = Main.layoutManager.primaryMonitor;
        if (!primary)
            return;
        const all = mode?.startsWith(ALL) || mode?.startsWith(ALL_PINNED);
        const tracking = this.windows.size > 0 && (mode === POINTER || mode?.startsWith(ALL));
        if (tracking && !this.watch)
            this.watch = getPointerWatcher().addWatch(WATCH_INTERVAL_MS, () => this.refresh());
        if (!tracking && this.watch) {
            this.watch.remove();
            this.watch = null;
        }
        const screens = Main.layoutManager.monitors;
        if (!mode) {
            this.screen = null;
        } else if (all) {
            const index = Number(mode.split(':')[1]);
            this.screen = screens[index] ?? primary;
            if (tracking && this.actions?.has_action(SELECT)) {
                const [x, y] = global.get_pointer();
                const pointer = screens.find(m => x >= m.x && y >= m.y && x < m.x + m.width && y < m.y + m.height);
                if (pointer && pointer !== this.screen)
                    this.actions.activate_action(SELECT, new GLib.Variant(INT32, pointer.index));
            }
        } else if (mode === POINTER || (mode === PINNED && !this.screen)) {
            const [x, y] = global.get_pointer();
            this.screen = screens.find(m => x >= m.x && y >= m.y &&
                x < m.x + m.width && y < m.y + m.height) ?? primary;
        } else if (mode !== PINNED || !screens.includes(this.screen)) {
            this.screen = primary;
        }
        for (const window of this.windows.keys())
            this.position(window);
    }

    track(window) {
        if (!window || window.get_transient_for() || window.get_gtk_application_id() !== APP_ID ||
            (![EDGE_LIGHT_TITLE, PANEL_TITLE].includes(window.get_title()) && slotIndex(window) === null) || this.windows.has(window))
            return;
        this.setOwner(window.get_gtk_unique_bus_name());
        this.windows.set(window, [
            window.connect('notify::minimized', () => this.refresh()),
            window.connect('shown', () => this.refresh()),
            window.connect('size-changed', () => this.position(window)),
            window.connect('unmanaged', () => {
                this.forget(window, true);
                if (!this.windows.size) {
                    this.setOwner(null);
                    this.screen = null;
                }
                this.refresh();
            }),
        ]);
        window.make_above();
        window.stick();
        this.refresh();
    }

    position(window) {
        const slot = slotIndex(window);
        const screen = slot === null ? this.screen ?? Main.layoutManager.primaryMonitor : Main.layoutManager.monitors[slot];
        if (!screen)
            return;
        if (this.actions?.get_action_state(PLACEMENT)?.deepUnpack()?.startsWith('all') &&
            window.get_monitor() !== screen.index)
            window.move_to_monitor(screen.index);
        const frame = window.get_frame_rect();
        if (window.get_title() === EDGE_LIGHT_TITLE) {
            if (frame.x !== screen.x || frame.y !== screen.y || frame.width !== screen.width || frame.height !== screen.height)
                window.move_resize_frame(false, screen.x, screen.y, screen.width, screen.height);
            return;
        }
        const fullscreen = Boolean(screen.inFullscreen);
        if (slot !== null && this.slotFullscreen.get(window) !== fullscreen && this.actions?.has_action(SLOT_FULL)) {
            this.slotFullscreen.set(window, fullscreen);
            const index = (slot + 1) * (fullscreen ? -1 : 1);
            this.actions.activate_action(SLOT_FULL, new GLib.Variant(INT32, index));
        }
        if (slot === null && this.fullscreen !== fullscreen && this.actions?.has_action(FULLSCREEN)) {
            this.fullscreen = fullscreen;
            this.actions.activate_action(FULLSCREEN, new GLib.Variant('b', fullscreen));
        }
        const area = Main.layoutManager.getWorkAreaForMonitor(screen.index);
        const x = area.x + Math.floor((area.width - frame.width) / 2);
        const actor = window.get_compositor_private();
        const panel = Main.layoutManager.panelBox;
        const primary = screen === Main.layoutManager.primaryMonitor;
        const integrated = primary && actor && actor.visible && !Main.overview.visible &&
            panel.visible && !screen.inFullscreen && !window.minimized && this.actions?.has_action(PANEL_HEIGHT);
        const height = integrated ? Math.round(panel.height) : 0;
        if (slot === null)
            this.publishHeight(height);
        if (!integrated) {
            if (this.panelState?.actor === actor)
                this.restorePanel();
            if (x !== frame.x || area.y !== frame.y)
                window.move_frame(false, x, area.y);
            return;
        }
        if (x !== frame.x || screen.y !== frame.y)
            window.move_frame(true, x, screen.y);
        if (this.panelState && this.panelState.actor !== actor)
            this.restorePanel();
        if (!this.panelState) {
            const style = Main.panel.get_style();
            this.panelState = {
                reactive: Main.panel.reactive,
                clockOffset: Main.panel._centerBox.translation_x,
                actor,
                translation: actor.translation_y,
                scale: actor.scale_y,
                style,
            };
            this.backdrops = Array.from({length: 2}, () => {
                const backdrop = new St.Widget({name: Main.panel.name, style, reactive: false});
                Main.uiGroup.insert_child_below(backdrop, panel);
                return backdrop;
            });
            Main.panel.set_style((style ?? '') + ';background-color: transparent; background-image: none;');
        }
        actor.translation_y = screen.y - window.get_frame_rect().y;
        const collapsed = frame.height <= COLLAPSED_HEIGHT;
        if (collapsed)
            this.notchWidth = frame.width;
        actor.scale_y = collapsed ? Math.max(1, (height + CONTOUR_OVERHANG) / frame.height) : 1;
        if (collapsed) {
            if (!this.foreground) {
                this.foreground = new Clutter.Clone({source: actor, reactive: false});
                Main.uiGroup.insert_child_above(this.foreground, panel);
            }
            this.foreground.set_position(x, screen.y);
            this.foreground.set_size(frame.width, height + CONTOUR_OVERHANG);
        } else {
            this.clearForeground();
        }
        const strip = Math.min(frame.width, this.notchWidth ?? DEFAULT_NOTCH_WIDTH);
        const side = (screen.width - strip) / 2;
        for (const [i, backdrop] of this.backdrops.entries()) {
            backdrop.set_position(screen.x + i * (side + strip), screen.y);
            backdrop.set_size(side, height);
        }
        Main.panel.reactive = false;
        Main.panel._centerBox.translation_x = this.panelState.clockOffset -
            (strip + Main.panel._centerBox.width) / 2;
    }

    publishHeight(height) {
        if (this.panelHeight !== height && this.actions?.has_action(PANEL_HEIGHT)) {
            this.actions.activate_action(PANEL_HEIGHT, new GLib.Variant(INT32, height));
            this.panelHeight = height;
        }
    }

    clearForeground() {
        this.foreground?.destroy();
        this.foreground = null;
    }

    restorePanel(gone = false) {
        this.clearForeground();
        if (!this.panelState)
            return;
        this.backdrops.forEach(actor => actor.destroy());
        this.backdrops = null;
        const {actor, scale, translation, reactive, clockOffset} = this.panelState;
        Main.panel.set_style(this.panelState.style);
        if (!gone) {
            actor.scale_y = scale;
            actor.translation_y = translation;
        }
        Main.panel.reactive = reactive;
        Main.panel._centerBox.translation_x = clockOffset;
        this.panelState = null;
    }

    forget(window, gone = false) {
        if (this.panelState?.actor === window.get_compositor_private())
            this.restorePanel(gone);
        this.slotFullscreen?.delete(window);
        this.windows.get(window)?.forEach(id => window.disconnect(id));
        this.windows.delete(window);
    }

    disable() {
        if (!this.overviewIds)
            return;
        this.overviewIds.forEach(id => Main.overview.disconnect(id));
        this.overviewIds = null;
        if (this.actions?.has_action(INPUT_SOURCE))
            this.actions.activate_action(INPUT_SOURCE, new GLib.Variant(INPUT_TYPE, [true, '']));
        this.inputs.disconnect(this.inputChanges);
        this.inputSignals.forEach(([source, id]) => source.disconnect(id));
        this.inputSignals = [];
        this.inputs = null;
        this.publishHeight(0);
        if (this.actions?.has_action(SLOT_FULL))
            for (const [window, fullscreen] of this.slotFullscreen ?? [])
                if (fullscreen)
                    this.actions.activate_action(SLOT_FULL, new GLib.Variant(INT32, slotIndex(window) + 1));
        if (this.fullscreen && this.actions?.has_action(FULLSCREEN))
            this.actions.activate_action(FULLSCREEN, new GLib.Variant('b', false));
        this.restorePanel();
        this.watch?.remove();
        this.watch = null;
        this.screen = null;
        this.setOwner(null);
        Main.layoutManager.panelBox.disconnect(this.panelId);
        global.display.disconnect(this.fullscreenId);
        global.window_manager.disconnect(this.mapId);
        global.display.disconnect(this.layoutId);
        for (const window of this.windows.keys()) {
            if (window.get_title() === PANEL_TITLE) {
                const area = Main.layoutManager.getWorkAreaForMonitor(window.get_monitor());
                window.move_frame(false, window.get_frame_rect().x, area.y);
            }
            window.unmake_above();
            window.unstick();
            this.forget(window);
        }
    }
}
