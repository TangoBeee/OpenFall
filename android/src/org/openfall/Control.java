package org.openfall;

import java.util.List;

class Control {
    final int window;
    final String path, cls, resource, name, role, position;

    Control(int window, String path, String cls, String resource, String name, String role, String position) {
        this.window = window;
        this.path = path;
        this.cls = cls;
        this.resource = resource;
        this.name = name;
        this.role = role;
        this.position = position;
    }

    private boolean matches(Control item) {
        return item.window == window && item.cls.equals(cls) && item.resource.equals(resource)
            && item.name.equals(name) && item.role.equals(role);
    }

    private static boolean unique(List<? extends Control> items, Control target) {
        int matches = 0;
        for (Control item : items) {
            if (target.matches(item)) matches++;
        }
        return matches == 1;
    }

    static <T extends Control> T find(List<T> seen, List<T> live, String path) {
        for (Control old : seen) if (old.path.equals(path)) {
            if (old.cls.isEmpty() || (old.resource.trim().isEmpty() && old.name.trim().isEmpty())) return null;
            if (!unique(seen, old) || !unique(live, old)) return null;
            for (T item : live) if (item.path.equals(path) && old.position.equals(item.position) && old.matches(item)) return item;
        }
        return null;
    }
}
