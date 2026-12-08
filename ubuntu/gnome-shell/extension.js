import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const APP_ID = 'io.github.nguyenhuy158.Notch';

export default class NotchPlacement extends Extension {
    enable() {
        this.windows = new Map();
        this.mapId = global.window_manager.connect('map', (_, actor) => this.track(actor.meta_window));
        this.layoutId = global.display.connect('workareas-changed', () => {
            for (const window of this.windows.keys())
                this.position(window);
        });
        for (const actor of global.get_window_actors())
            this.track(actor.meta_window);
    }

    track(window) {
        if (!window || window.get_transient_for() || window.get_gtk_application_id() !== APP_ID || this.windows.has(window))
            return;
        this.windows.set(window, [
            window.connect('size-changed', () => this.position(window)),
            window.connect('unmanaged', () => this.forget(window)),
        ]);
        window.make_above();
        window.stick();
        this.position(window);
    }

    position(window) {
        const monitor = Main.layoutManager.primaryIndex;
        if (monitor < 0)
            return;
        const area = Main.layoutManager.getWorkAreaForMonitor(monitor);
        const frame = window.get_frame_rect();
        const x = area.x + Math.floor((area.width - frame.width) / 2);
        if (x !== frame.x || area.y !== frame.y)
            window.move_frame(false, x, area.y);
    }

    forget(window) {
        const ids = this.windows.get(window);
        if (ids)
            ids.forEach(id => window.disconnect(id));
        this.windows.delete(window);
    }

    disable() {
        global.window_manager.disconnect(this.mapId);
        global.display.disconnect(this.layoutId);
        for (const window of this.windows.keys()) {
            window.unmake_above();
            window.unstick();
            this.forget(window);
        }
    }
}
