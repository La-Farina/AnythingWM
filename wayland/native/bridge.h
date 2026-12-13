#ifndef ANYTHINGWM_BRIDGE_H
#define ANYTHINGWM_BRIDGE_H
#include <stdint.h>
#include <stdbool.h>
/* Opaque handles isolate the unstable wlroots structs from the Rust policy. */
struct wp_server;
struct wp_view;
struct wp_server *wp_create(void *policy, int inherited_fd);
int wp_run(struct wp_server *s);
bool wp_test_attach(struct wp_server *s, int fd);
void wp_destroy(struct wp_server *s);
void wp_quit(struct wp_server *s);
void wp_place(struct wp_view *v, int x, int y, int w, int h, int border, uint32_t rgb, bool visible, bool active, bool full, bool tiled);
void wp_focus(struct wp_server *s, struct wp_view *v);
void wp_close(struct wp_view *v);
void wp_outline(struct wp_server *s, int x, int y, int w, int h, uint32_t color);
void wp_background(struct wp_server *s, uint32_t color);
void wp_menu_timer(struct wp_server *s, int ms);
uint32_t wp_keysym(const char *name);
/* Rust callbacks. Buttons: 1 left, 2 middle, 3 right. */
void policy_output(void *p, int w, int h);
void policy_map(void *p, struct wp_view *v, int w, int h, bool transient);
void policy_unmap(void *p, struct wp_view *v);
bool policy_key(void *p, uint32_t sym, uint32_t mods, bool layer_focused);
bool policy_button(void *p, struct wp_view *v, uint32_t button, bool pressed, uint32_t mods, double x, double y);
bool policy_motion(void *p, double x, double y);
bool policy_scroll(void *p, uint32_t mods, double delta, double x, double y);
void policy_activate(void *p, struct wp_view *v);
void policy_fullscreen(void *p, struct wp_view *v, bool full);
bool policy_client_drag(void *p, struct wp_view *v, uint32_t button, uint32_t edges, double x, double y);
void policy_menu(void *p);
void policy_started(void *p);
#endif
