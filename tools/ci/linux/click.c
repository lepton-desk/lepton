/* click <x> <y> <width> <height>: one left click at x,y on an output of that size, through
 * wlroots' virtual pointer. `swaymsg seat - cursor press` is not enough on a headless
 * sway: the seat has no pointer, so no application is told. wpe-window.sh builds this. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <wayland-client.h>
#include "virtual-pointer.h"

static struct zwlr_virtual_pointer_manager_v1 *manager;

static void global(void *data, struct wl_registry *registry, uint32_t name, const char *interface, uint32_t version) {
    (void)data;
    (void)version;
    if (strcmp(interface, zwlr_virtual_pointer_manager_v1_interface.name) == 0)
        manager = wl_registry_bind(registry, name, &zwlr_virtual_pointer_manager_v1_interface, 1);
}
static void removed(void *data, struct wl_registry *registry, uint32_t name) {
    (void)data;
    (void)registry;
    (void)name;
}
static const struct wl_registry_listener listener = {global, removed};

/* Sends what was asked and leaves the application 200 ms to hear of it. */
static void settle(struct wl_display *display, struct zwlr_virtual_pointer_v1 *pointer) {
    const struct timespec pause = {0, 200 * 1000 * 1000};
    zwlr_virtual_pointer_v1_frame(pointer);
    wl_display_roundtrip(display);
    nanosleep(&pause, NULL);
}

int main(int argc, char **argv) {
    if (argc != 5) {
        fprintf(stderr, "usage: click <x> <y> <width> <height>\n");
        return 2;
    }
    struct wl_display *display = wl_display_connect(NULL);
    if (!display) {
        fprintf(stderr, "click: no compositor\n");
        return 1;
    }
    wl_registry_add_listener(wl_display_get_registry(display), &listener, NULL);
    wl_display_roundtrip(display);
    if (!manager) {
        fprintf(stderr, "click: the compositor has no virtual pointer\n");
        return 1;
    }
    struct zwlr_virtual_pointer_v1 *pointer = zwlr_virtual_pointer_manager_v1_create_virtual_pointer(manager, NULL);
    const uint32_t x = (uint32_t)atoi(argv[1]), y = (uint32_t)atoi(argv[2]);
    const uint32_t width = (uint32_t)atoi(argv[3]), height = (uint32_t)atoi(argv[4]);
    const uint32_t left = 0x110; /* BTN_LEFT */
    settle(display, pointer);
    zwlr_virtual_pointer_v1_motion_absolute(pointer, 0, x, y, width, height);
    settle(display, pointer);
    zwlr_virtual_pointer_v1_button(pointer, 1, left, WL_POINTER_BUTTON_STATE_PRESSED);
    settle(display, pointer);
    zwlr_virtual_pointer_v1_button(pointer, 2, left, WL_POINTER_BUTTON_STATE_RELEASED);
    settle(display, pointer);
    zwlr_virtual_pointer_v1_destroy(pointer);
    wl_display_roundtrip(display);
    wl_display_disconnect(display);
    return 0;
}
