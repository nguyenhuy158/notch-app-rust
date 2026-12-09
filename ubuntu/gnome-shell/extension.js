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
const PINNED = 'pinned';
const WATCH_INTERVAL_MS = 250;

export default class NotchPlacement extends Extension {
    enable() {
        this.windows = new Map();
        this.mapId = global.window_manager.connect('map', (_, actor) => this.track(actor.meta_window));
        this.layoutId = global.display.connect('workareas-changed', () => this.refresh());
        for (const actor of global.get_window_actors())
            this.track(actor.meta_window);
        this.refresh();
    }

    setOwner(owner) {
        if (owner === this.owner)
            return;
        this.actionIds?.forEach(id => this.actions.disconnect(id));
        this.owner = owner;
        this.actions = owner ? Gio.DBusActionGroup.get(Gio.DBus.session, owner, ACTION_PATH) : null;
        this.actionIds = this.actions ? ['action-added', 'action-removed', 'action-state-changed'].map(signal =>
            this.actions.connect(signal + '::' + PLACEMENT, () => this.refresh())) : [];
    }

    refresh() {
        const mode = this.actions?.get_action_state(PLACEMENT)?.deepUnpack();
        const primary = Main.layoutManager.primaryMonitor;
        if (!primary)
            return;
        const tracking = this.windows.size > 0 && mode === POINTER;
        if (tracking && !this.watch)
            this.watch = getPointerWatcher().addWatch(WATCH_INTERVAL_MS, () => this.refresh());
        if (!tracking && this.watch) {
            this.watch.remove();
            this.watch = null;
        }
        const screens = Main.layoutManager.monitors;
        if (!mode) {
            this.screen = null;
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
            ![EDGE_LIGHT_TITLE, PANEL_TITLE].includes(window.get_title()) || this.windows.has(window))
            return;
        this.setOwner(window.get_gtk_unique_bus_name());
        this.windows.set(window, [
            window.connect('size-changed', () => this.position(window)),
            window.connect('unmanaged', () => {
                this.forget(window);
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
        const screen = this.screen ?? Main.layoutManager.primaryMonitor;
        if (!screen)
            return;
        const frame = window.get_frame_rect();
        if (window.get_title() === EDGE_LIGHT_TITLE) {
            if (frame.x !== screen.x || frame.y !== screen.y || frame.width !== screen.width || frame.height !== screen.height)
                window.move_resize_frame(false, screen.x, screen.y, screen.width, screen.height);
            return;
        }
        const area = Main.layoutManager.getWorkAreaForMonitor(screen.index);
        const x = area.x + Math.floor((area.width - frame.width) / 2);
        if (x !== frame.x || area.y !== frame.y)
            window.move_frame(false, x, area.y);
    }

    forget(window) {
        this.windows.get(window)?.forEach(id => window.disconnect(id));
        this.windows.delete(window);
    }

    disable() {
        this.watch?.remove();
        this.watch = null;
        this.screen = null;
        this.setOwner(null);
        global.window_manager.disconnect(this.mapId);
        global.display.disconnect(this.layoutId);
        for (const window of this.windows.keys()) {
            window.unmake_above();
            window.unstick();
            this.forget(window);
        }
    }
}
