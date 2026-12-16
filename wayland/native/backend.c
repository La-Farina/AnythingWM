/* AnythingWM wlroots platform adapter. Rust owns all window-management policy.
 * API organization informed by tinywl (wlroots 0.18.2), MIT notice adjacent. */
#include "bridge.h"
#include <wlr/interfaces/wlr_buffer.h>
#include <drm_fourcc.h>
#ifdef __GLIBC__
#include <malloc.h>
#endif
#include <wlr/config.h>
#if WLR_HAS_SESSION
#include <wlr/backend/session.h>
#endif
#if WLR_HAS_XWAYLAND && __has_include(<xcb/xcb_ewmh.h>) && __has_include(<xcb/xcb_icccm.h>)
#define AWM_X11 1
#include <wlr/xwayland/xwayland.h>
#endif
#include <wlr/types/wlr_fractional_scale_v1.h>
#include <wlr/types/wlr_screencopy_v1.h>
#include <wlr/types/wlr_touch.h>
#include <wlr/types/wlr_tablet_tool.h>
#include <math.h>
#include <wlr/types/wlr_session_lock_v1.h>
#include <wlr/types/wlr_tablet_v2.h>
#include <assert.h>
#include <signal.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <linux/input-event-codes.h>
#include <wayland-server-core.h>
#include <wlr/backend.h>
#include <wlr/render/allocator.h>
#include <wlr/render/wlr_renderer.h>
#include <wlr/types/wlr_compositor.h>
#include <wlr/types/wlr_subcompositor.h>
#include <wlr/types/wlr_cursor.h>
#include <wlr/types/wlr_cursor_shape_v1.h>
#include <wlr/types/wlr_data_device.h>
#include <wlr/types/wlr_primary_selection.h>
#include <wlr/types/wlr_primary_selection_v1.h>
#include <wlr/types/wlr_keyboard.h>
#include <wlr/types/wlr_pointer.h>
#include <wlr/types/wlr_output.h>
#include <wlr/types/wlr_output_layout.h>
#include <wlr/types/wlr_scene.h>
#include <wlr/types/wlr_seat.h>
#include <wlr/types/wlr_xcursor_manager.h>
#include <wlr/types/wlr_xdg_shell.h>
#include <wlr/types/wlr_xdg_decoration_v1.h>
#include <wlr/types/wlr_layer_shell_v1.h>
#include <wlr/types/wlr_xdg_output_v1.h>
#include <wlr/types/wlr_xdg_activation_v1.h>
#include <wlr/types/wlr_viewporter.h>
#include <wlr/types/wlr_virtual_keyboard_v1.h>
#include <wlr/types/wlr_virtual_pointer_v1.h>
#include <wlr/util/log.h>
#include <xkbcommon/xkbcommon.h>

#define LISTEN(sig, obj, member, fn) do { (obj)->member.notify = fn; wl_signal_add((sig), &(obj)->member); } while (0)
#define UNLINK(obj, member) wl_list_remove(&(obj)->member.link)
struct contact {struct wlr_touch *device; int id;double dx,dy;};
struct wp_server {
    struct wlr_scene_tree *desktop,*shield;
    struct wlr_scene_rect *black;
    struct wl_list lock_views;
    struct wlr_session_lock_v1 *lock;
    bool locked;
    struct wl_listener new_lock,lock_destroy,lock_surface,unlock;
    struct contact contacts[32];
    struct wlr_tablet_manager_v2 *tablets;
    struct wlr_scene_tree *icons;
    bool pen_click;
    struct wl_listener on_drag,tool_proximity;
    struct wlr_session *session;
    struct wl_listener drag_request, touch_down,touch_up,touch_motion,touch_frame,touch_cancel,tool_axis,tool_tip;
    float scale;
    struct wl_listener scale_surface;
#if AWM_X11
    struct wlr_xwayland *xwayland;
    struct wl_listener xnew;
#endif
    void *policy;
    struct wl_display *display;
    struct wlr_backend *backend;
    struct wlr_renderer *renderer;
    struct wlr_allocator *allocator;
    struct wlr_scene *scene;
    struct wlr_scene_output_layout *scene_layout;
    struct wlr_output_layout *layout;
    struct wlr_scene_tree *layers[4], *windows, *outline_tree;
    struct wlr_scene_rect *background, *outline[4];
    struct wlr_cursor *cursor;
    struct wlr_xcursor_manager *cursor_mgr;
    struct wlr_buffer *arrow_buffer;
    bool showing_arrow;
    struct xkb_keymap *physical_map;
    struct wl_event_source *trim_timer;
    struct wlr_seat *seat;
    struct wl_list outputs, keyboards, pointers, layer_views, views;
    struct wp_view *focused;
    struct wp_layer *keyboard_layer;
    struct wl_event_source *menu_timer, *sigint, *sigterm;
    const char *socket;
    bool stopping, gesturing, inherited_test;
    bool swallowed[KEY_MAX+1];
    struct wl_listener new_output, layout_change, new_input, new_toplevel, new_popup, new_layer,
        new_decoration, activation, test_keyboard, test_pointer, motion, absolute, button, axis, frame, request_cursor, request_shape,
        selection, primary;
};
struct wp_output {
    struct wl_listener present;
    bool protected_frame,awaiting;
    uint32_t lock_seq;
    struct wp_server *s;
    struct wlr_output *output;
    struct wlr_scene_output *scene_output;
    struct wl_list link;
    struct wl_listener frame, state, destroy;
};
struct wp_view {
    struct wp_server *s;
    struct wlr_surface *surface;
#if AWM_X11
    struct wlr_xwayland_surface *xs;
    struct wl_listener associate,dissociate,configure;
    bool popup_x;
#endif
    struct wlr_xdg_toplevel *top;
    struct wlr_scene_tree *tree, *surface_tree;
    struct wlr_scene_rect *border_rect[4];
    struct wl_list link;
    bool mapped, active, full, tiled;
    int width, height;
    struct wl_listener map, unmap, commit, destroy, fullscreen, maximize, move, resize;
};
struct wp_layer {
    struct wp_server *s;
    struct wlr_layer_surface_v1 *layer;
    struct wlr_scene_layer_surface_v1 *scene_layer;
    struct wl_list link;
    struct wl_listener map, unmap, commit, destroy, popup;
};
struct wp_keyboard {
    struct wp_server *s;
    struct wlr_keyboard *keyboard;
    bool swallowed[KEY_MAX+1];
    struct wl_list link;
    struct wl_listener key, modifiers, destroy;
};
struct wp_pointer {
    struct wlr_touch *touch;
    struct wp_server *s;
    struct wl_list link;
    struct wl_listener destroy;
};
struct wp_popup {
    struct wlr_xdg_popup *popup;
    struct wl_listener commit, destroy;
};
struct wp_decoration {
    struct wlr_xdg_toplevel_decoration_v1 *deco;
    struct wl_listener mode, commit, destroy;
};
static void arrange_layers(struct wp_server *s);
static void update_layer_focus(struct wp_server *s);
static void pointer_focus(struct wp_server *s, uint32_t time);
static void rgba(uint32_t n, float c[4]) {
    c[0]=((n>>16)&255)/255.f; c[1]=((n>>8)&255)/255.f; c[2]=(n&255)/255.f; c[3]=1.f;
}
// Keep one small immutable ARGB image instead of decoding every cursor
// and every animation frame just to show a pointer over the desktop.
struct arrow_image {
    struct wlr_buffer base;
    uint32_t pixels[24][16];
};
static void image_destroy(struct wlr_buffer *buf) { free(buf); }
static bool image_read(struct wlr_buffer *buf, uint32_t flags, void **data,
                       uint32_t *format, size_t *stride) {
    if (flags & WLR_BUFFER_DATA_PTR_ACCESS_WRITE) return false;
    struct arrow_image *img = (struct arrow_image *)buf;
    *data = img->pixels;
    *stride = sizeof(img->pixels[0]);
    *format = DRM_FORMAT_ARGB8888;
    return true;
}
static void image_end(struct wlr_buffer *buf) {}
static struct wlr_buffer *make_arrow(void) {
    static const struct wlr_buffer_impl impl = {
        .destroy=image_destroy, .begin_data_ptr_access=image_read,
        .end_data_ptr_access=image_end,
    };
    static const char *const rows[] = {
        "#", "##", "#.#", "#..#", "#...#", "#....#", "#.....#",
        "#......#", "#.......#", "#........#", "#.........#",
        "#..........#", "#...........#", "#.......######",
        "#...##..#", "#..# #...#", "#.#   #..#", "##    #...#",
        "#      #..#", "       #...#", "        #..#", "        ###",
    };
    struct arrow_image *img=calloc(1,sizeof(*img));
    if(!img)return NULL;
    for(size_t y=0;y<sizeof(rows)/sizeof(rows[0]);y++)
        for(size_t x=0;rows[y][x];x++)
            img->pixels[y+1][x+1]=rows[y][x]=='#'?0xffffffff:
                rows[y][x]=='.'?0xff111111:0;
    wlr_buffer_init(&img->base,&impl,16,24);
    return &img->base;
}
static void arrow(struct wp_server *s) {
    if(s->showing_arrow)return;
    if(s->arrow_buffer)wlr_cursor_set_buffer(s->cursor,s->arrow_buffer,1,1,1);
    else wlr_cursor_set_xcursor(s->cursor,s->cursor_mgr,"left_ptr");
    s->showing_arrow=true;
}
#ifdef __GLIBC__
static int trim_idle(void *unused) {
    malloc_trim(0);
    return 0;
}
#endif
// One shot after a burst of allocations; never poll or trim per frame.
static void reclaim_later(struct wp_server *s) {
    if(s->trim_timer&&!s->stopping)wl_event_source_timer_update(s->trim_timer,300);
}
static uint32_t mods(struct wp_server *s) {
    struct wlr_keyboard *k=wlr_seat_get_keyboard(s->seat);
    return k ? wlr_keyboard_get_modifiers(k) : 0;
}
uint32_t wp_keysym(const char *name) { return xkb_keysym_to_lower(xkb_keysym_from_name(name, XKB_KEYSYM_NO_FLAGS)); }
static void keyboard_enter(struct wp_server *s, struct wlr_surface *surf) {
    if(s->locked&&(!surf||!s->lock||!wlr_session_lock_surface_v1_try_from_wlr_surface(surf)))return;
    if (!surf) { wlr_seat_keyboard_notify_clear_focus(s->seat); return; }
    if (s->seat->keyboard_state.focused_surface == surf) return;
    struct wlr_keyboard *k=wlr_seat_get_keyboard(s->seat);
    if (!k) return;
    uint32_t codes[WLR_KEYBOARD_KEYS_CAP]; size_t n=0;
    struct wp_keyboard *kb;
    wl_list_for_each(kb,&s->keyboards,link) if (kb->keyboard==k) {
        for (size_t i=0;i<k->num_keycodes && n<WLR_KEYBOARD_KEYS_CAP;i++) {
            uint32_t code=k->keycodes[i];
            if (code>KEY_MAX || !kb->swallowed[code]) codes[n++]=code;
        }
        break;
    }
    wlr_seat_keyboard_notify_enter(s->seat,surf,codes,n,&k->modifiers);
}
void wp_focus(struct wp_server *s, struct wp_view *v) {
    if (s->stopping) return;
    if(v&&s->keyboard_layer&&s->keyboard_layer->layer->current.keyboard_interactive==ZWLR_LAYER_SURFACE_V1_KEYBOARD_INTERACTIVITY_ON_DEMAND)s->keyboard_layer=NULL;
    s->focused=v;
    if (v) wlr_scene_node_raise_to_top(&v->tree->node);
    if (s->keyboard_layer) keyboard_enter(s,s->keyboard_layer->layer->surface);
    else keyboard_enter(s,v ? v->surface : NULL);
}
void wp_place(struct wp_view *v,int x,int y,int w,int h,int border,uint32_t rgb,bool visible,bool active,bool full,bool tiled) {
    if (!v || !v->mapped) return;
    if (w<1) w=1;
    if (h<1) h=1;
    wlr_scene_node_set_enabled(&v->tree->node,visible);
    if (!visible) active=false;
    if (v->active!=active) { v->active=active; if(v->top)wlr_xdg_toplevel_set_activated(v->top,active);
#if AWM_X11
        else wlr_xwayland_surface_activate(v->xs,active);
#endif
     }
    if (!visible) return;
    wlr_scene_node_set_position(&v->tree->node,x,y);
    wlr_scene_node_set_position(&v->surface_tree->node,border,border);
    float c[4]; rgba(rgb,c);
    // Only draw the four border strips, not an opaque rectangle behind
    // the client: transparent Wayland surfaces retain their transparency.
    int edges[4][4]={{0,0,w+2*border,border},{0,h+border,w+2*border,border},{0,border,border,h},{w+border,border,border,h}};
    for(int i=0;i<4;i++){
        wlr_scene_node_set_enabled(&v->border_rect[i]->node,border>0);
        if(border>0){
            wlr_scene_node_set_position(&v->border_rect[i]->node,edges[i][0],edges[i][1]);
            wlr_scene_rect_set_size(v->border_rect[i],edges[i][2],edges[i][3]);
            wlr_scene_rect_set_color(v->border_rect[i],c);
        }
    }
#if AWM_X11
    if(v->xs){
        wlr_xwayland_surface_configure(v->xs,x+border,y+border,w,h);
        if(v->full!=full)wlr_xwayland_surface_set_fullscreen(v->xs,full);
        v->full=full;return;
    }
#endif
    if (v->width!=w||v->height!=h) {
        v->width=w;v->height=h;wlr_xdg_toplevel_set_size(v->top,w,h);
    }
    if (v->full!=full) { v->full=full;wlr_xdg_toplevel_set_fullscreen(v->top,full); }
    if (v->tiled!=tiled) { v->tiled=tiled;wlr_xdg_toplevel_set_tiled(v->top,tiled?15:0); }
}
void wp_close(struct wp_view *v) { if(!v||!v->mapped)return;
#if AWM_X11
    if(v->xs){wlr_xwayland_surface_close(v->xs);return;}
#endif
    wlr_xdg_toplevel_send_close(v->top); }
void wp_outline(struct wp_server *s,int x,int y,int w,int h,uint32_t color) {
    bool enabled=w>0&&h>0;
    wlr_scene_node_set_enabled(&s->outline_tree->node,enabled);
    if(!enabled)return;
    float c[4];rgba(color,c);
    int r[4][4]={{x,y,w,2},{x,y+h-2,w,2},{x,y,2,h},{x+w-2,y,2,h}};
    for(int i=0;i<4;i++){
        wlr_scene_node_set_position(&s->outline[i]->node,r[i][0],r[i][1]);
        wlr_scene_rect_set_size(s->outline[i],r[i][2],r[i][3]);
        wlr_scene_rect_set_color(s->outline[i],c);
    }
}
void wp_background(struct wp_server *s,uint32_t rgb) { float c[4];rgba(rgb,c);wlr_scene_rect_set_color(s->background,c); }
void wp_quit(struct wp_server *s) { wl_display_terminate(s->display); }
static int stop_signal(int sig,void *data){ wp_quit(data); return 0; }
static int menu_tick(void *data){struct wp_server *s=data; if(!s->stopping)policy_menu(s->policy);return 0;}
void wp_menu_timer(struct wp_server *s,int ms){wl_event_source_timer_update(s->menu_timer,ms);}

static void view_map(struct wl_listener *l,void *data) {
    struct wp_view *v=wl_container_of(l,v,map);
    v->mapped=true;v->width=v->height=0;
    struct wlr_box g; wlr_xdg_surface_get_geometry(v->top->base,&g);
    if(!v->s->stopping)policy_map(v->s->policy,v,g.width,g.height,v->top->parent!=NULL);
    if(v->top->requested.fullscreen && !v->s->stopping)policy_fullscreen(v->s->policy,v,true);
}
static void view_unmap(struct wl_listener *l,void *data) {
    struct wp_view *v=wl_container_of(l,v,unmap);
    v->mapped=false;v->active=v->full=v->tiled=false;
    wlr_scene_node_set_enabled(&v->tree->node,false);
    if(v->s->focused==v)v->s->focused=NULL;
    reclaim_later(v->s);
    if(!v->s->stopping)policy_unmap(v->s->policy,v);
}
#if AWM_X11
static void xmap(struct wl_listener *l,void *data){
    struct wp_view *v=wl_container_of(l,v,map);
    v->popup_x=v->xs->override_redirect;
    if(v->popup_x){
        v->tree->node.data=NULL;
        wlr_scene_node_set_position(&v->tree->node,v->xs->x,v->xs->y);
        wlr_scene_node_set_enabled(&v->tree->node,true);
        wlr_scene_node_raise_to_top(&v->tree->node);return;
    }
    v->tree->node.data=v;v->mapped=true;
    if(!v->s->stopping)policy_map(v->s->policy,v,v->xs->width,v->xs->height,v->xs->parent!=NULL);
}
static void xunmap(struct wl_listener *l,void *data){
    struct wp_view *v=wl_container_of(l,v,unmap);
    if(v->mapped)view_unmap(l,data);
    else wlr_scene_node_set_enabled(&v->tree->node,false);
}
static void xassociate(struct wl_listener *l,void *data){
    struct wp_view *v=wl_container_of(l,v,associate);
    v->surface=v->xs->surface;
    v->surface_tree=wlr_scene_subsurface_tree_create(v->tree,v->surface);
    LISTEN(&v->surface->events.map,v,map,xmap);
    LISTEN(&v->surface->events.unmap,v,unmap,xunmap);
    if(v->surface->mapped)xmap(&v->map,NULL);
}
static void xdissociate(struct wl_listener *l,void *data){
    struct wp_view *v=wl_container_of(l,v,dissociate);
    if(!v->surface)return;
    xunmap(&v->unmap,NULL);UNLINK(v,map);UNLINK(v,unmap);
    wlr_scene_node_destroy(&v->surface_tree->node);
    v->surface_tree=NULL;v->surface=NULL;
}
static void xdestroy(struct wl_listener *l,void *data){
    struct wp_view *v=wl_container_of(l,v,destroy);
    xdissociate(&v->dissociate,NULL);
    UNLINK(v,associate);UNLINK(v,dissociate);UNLINK(v,configure);UNLINK(v,destroy);UNLINK(v,fullscreen);
    wl_list_remove(&v->link);wlr_scene_node_destroy(&v->tree->node);free(v);
}
static void xconfigure(struct wl_listener *l,void *data){
    struct wp_view *v=wl_container_of(l,v,configure);
    struct wlr_xwayland_surface_configure_event *e=data;
    if(!v->mapped){
        wlr_xwayland_surface_configure(v->xs,e->x,e->y,e->width,e->height);
        if(v->popup_x)wlr_scene_node_set_position(&v->tree->node,e->x,e->y);
    }else wlr_xwayland_surface_configure(v->xs,v->xs->x,v->xs->y,v->xs->width,v->xs->height);
}
static void xfull(struct wl_listener *l,void *data){
    struct wp_view *v=wl_container_of(l,v,fullscreen);
    if(v->mapped&&!v->s->stopping)policy_fullscreen(v->s->policy,v,v->xs->fullscreen);
}
static void xnew(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,xnew);struct wp_view *v=calloc(1,sizeof(*v));if(!v)return;
    v->s=s;v->xs=data;v->tree=wlr_scene_tree_create(s->windows);
    const float clear[4]={0};for(int i=0;i<4;i++)v->border_rect[i]=wlr_scene_rect_create(v->tree,1,1,clear);
    wlr_scene_node_set_enabled(&v->tree->node,false);
    wl_list_insert(&s->views,&v->link);
    LISTEN(&v->xs->events.associate,v,associate,xassociate);
    LISTEN(&v->xs->events.dissociate,v,dissociate,xdissociate);
    LISTEN(&v->xs->events.request_configure,v,configure,xconfigure);
    LISTEN(&v->xs->events.request_fullscreen,v,fullscreen,xfull);
    LISTEN(&v->xs->events.destroy,v,destroy,xdestroy);
}
#endif
static void view_commit(struct wl_listener *l,void *data) {
    struct wp_view *v=wl_container_of(l,v,commit);
    if(v->top->base->initial_commit)wlr_xdg_toplevel_set_size(v->top,0,0);
}
static void view_destroy(struct wl_listener *l,void *data) {
    struct wp_view *v=wl_container_of(l,v,destroy);
    UNLINK(v,map);UNLINK(v,unmap);UNLINK(v,commit);UNLINK(v,destroy);
    UNLINK(v,fullscreen);UNLINK(v,maximize);UNLINK(v,move);UNLINK(v,resize);
    wl_list_remove(&v->link);
    wlr_scene_node_destroy(&v->tree->node);
    free(v);
}
static void view_fullscreen(struct wl_listener *l,void *data){
    struct wp_view *v=wl_container_of(l,v,fullscreen);
    if(v->mapped&&!v->s->stopping)policy_fullscreen(v->s->policy,v,v->top->requested.fullscreen);
    if(v->top->base->initialized)wlr_xdg_surface_schedule_configure(v->top->base);
}
static void view_maximize(struct wl_listener *l,void *data){
    struct wp_view *v=wl_container_of(l,v,maximize);
    // Mono mode and fullscreen are explicit WM states; acknowledge maximize without changing layout.
    if(!v->top->base->initialized)return;
    wlr_xdg_toplevel_set_maximized(v->top,false);
    if(v->top->base->initialized)wlr_xdg_surface_schedule_configure(v->top->base);
}
static bool valid_drag(struct wp_view *v,struct wlr_seat_client *seat,uint32_t serial) {
    return v->mapped&&seat&&seat->seat==v->s->seat&&
        wlr_seat_validate_pointer_grab_serial(v->s->seat,v->top->base->surface,serial);
}
static void view_move(struct wl_listener *l,void *data){
    struct wp_view *v=wl_container_of(l,v,move);struct wlr_xdg_toplevel_move_event *e=data;
    if(valid_drag(v,e->seat,e->serial))v->s->gesturing=policy_client_drag(v->s->policy,v,1,0,v->s->cursor->x,v->s->cursor->y);
}
static void view_resize(struct wl_listener *l,void *data){
    struct wp_view *v=wl_container_of(l,v,resize);struct wlr_xdg_toplevel_resize_event *e=data;
    if(valid_drag(v,e->seat,e->serial))v->s->gesturing=policy_client_drag(v->s->policy,v,1,e->edges,v->s->cursor->x,v->s->cursor->y);
}
static void new_toplevel(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,new_toplevel);struct wlr_xdg_toplevel *top=data;
    struct wp_view *v=calloc(1,sizeof(*v));if(!v){wl_client_post_no_memory(top->base->client->client);return;}
    v->s=s;v->top=top;v->surface=top->base->surface;
    v->tree=wlr_scene_tree_create(s->windows);
    float clear[4]={0,0,0,1};for(int i=0;i<4;i++)v->border_rect[i]=wlr_scene_rect_create(v->tree,1,1,clear);
    v->surface_tree=wlr_scene_xdg_surface_create(v->tree,top->base);
    v->tree->node.data=v;top->base->data=v->surface_tree;
    wlr_scene_node_set_enabled(&v->tree->node,false);
    wl_list_insert(&s->views,&v->link);
    LISTEN(&top->base->surface->events.map,v,map,view_map);
    LISTEN(&top->base->surface->events.unmap,v,unmap,view_unmap);
    LISTEN(&top->base->surface->events.commit,v,commit,view_commit);
    LISTEN(&top->events.destroy,v,destroy,view_destroy);
    LISTEN(&top->events.request_fullscreen,v,fullscreen,view_fullscreen);
    LISTEN(&top->events.request_maximize,v,maximize,view_maximize);
    LISTEN(&top->events.request_move,v,move,view_move);
    LISTEN(&top->events.request_resize,v,resize,view_resize);
}
static void popup_commit(struct wl_listener *l,void *data){
    struct wp_popup *p=wl_container_of(l,p,commit);
    if(p->popup->base->initial_commit){
        if(!p->popup->base->data && p->popup->parent){
            struct wlr_xdg_surface *parent=wlr_xdg_surface_try_from_wlr_surface(p->popup->parent);
            if(parent&&parent->data)p->popup->base->data=wlr_scene_xdg_surface_create(parent->data,p->popup->base);
            else {
                struct wlr_layer_surface_v1 *layer=wlr_layer_surface_v1_try_from_wlr_surface(p->popup->parent);
                if(layer&&layer->data){
                    struct wp_layer *lp=layer->data;
                    p->popup->base->data=wlr_scene_xdg_surface_create(lp->scene_layer->tree,p->popup->base);
                }
            }
        }
        wlr_xdg_surface_schedule_configure(p->popup->base);
    }
}
static void popup_destroy(struct wl_listener *l,void *data){
    struct wp_popup *p=wl_container_of(l,p,destroy);UNLINK(p,commit);UNLINK(p,destroy);free(p);
}
static void new_popup(struct wl_listener *l,void *data){
    struct wlr_xdg_popup *xdg=data;struct wp_popup *p=calloc(1,sizeof(*p));if(!p)return;
    p->popup=xdg;LISTEN(&xdg->base->surface->events.commit,p,commit,popup_commit);
    LISTEN(&xdg->events.destroy,p,destroy,popup_destroy);
}
static void layer_popup(struct wl_listener *l,void *data){
    struct wp_layer *v=wl_container_of(l,v,popup);struct wlr_xdg_popup *popup=data;
    if(!popup->base->data)popup->base->data=wlr_scene_xdg_surface_create(v->scene_layer->tree,popup->base);
}
static void update_layer_focus(struct wp_server *s){
    if(s->stopping)return;
    struct wp_layer *chosen=NULL,*v;
    // Overlay is above top; a mapped exclusive keyboard layer takes focus.
    wl_list_for_each(v,&s->layer_views,link){
        if(v->layer->surface->mapped&&v->layer->current.keyboard_interactive==ZWLR_LAYER_SURFACE_V1_KEYBOARD_INTERACTIVITY_EXCLUSIVE)
            if(!chosen||v->layer->current.layer>chosen->layer->current.layer)chosen=v;
    }
    if(!chosen&&s->keyboard_layer&&s->keyboard_layer->layer->surface->mapped&&
       s->keyboard_layer->layer->current.keyboard_interactive==ZWLR_LAYER_SURFACE_V1_KEYBOARD_INTERACTIVITY_ON_DEMAND)
       chosen=s->keyboard_layer;
    s->keyboard_layer=chosen;
    if(chosen)keyboard_enter(s,chosen->layer->surface);
    else keyboard_enter(s,s->focused?s->focused->surface:NULL);
}
static void arrange_layers(struct wp_server *s){
    if(s->stopping)return;
    struct wp_output *out;
    wl_list_for_each(out,&s->outputs,link){
        struct wlr_box full,usable;wlr_output_layout_get_box(s->layout,out->output,&full);usable=full;
        // Initial commits and exclusive zones are configured first.
        for(int pass=0;pass<2;pass++)for(int z=3;z>=0;z--){
            struct wp_layer *v;
            wl_list_for_each(v,&s->layer_views,link){
                struct wlr_layer_surface_v1 *l=v->layer;
                if(l->output!=out->output||!l->initialized||(int)l->current.layer!=z)continue;
                if((l->current.exclusive_zone>0)!=(pass==0))continue;
                wlr_scene_node_reparent(&v->scene_layer->tree->node,s->layers[z]);
                bool active=l->surface->mapped;
                struct wlr_box temp=usable;
                wlr_scene_layer_surface_v1_configure(v->scene_layer,&full,active?&usable:&temp);
            }
        }
    }
}
static void layer_commit(struct wl_listener *l,void *data){
    struct wp_layer *v=wl_container_of(l,v,commit);
    if(v->layer->initial_commit||v->layer->current.committed){arrange_layers(v->s);update_layer_focus(v->s);}
}
static void layer_map(struct wl_listener *l,void *data){
    struct wp_layer *v=wl_container_of(l,v,map);arrange_layers(v->s);update_layer_focus(v->s);
}
static void layer_unmap(struct wl_listener *l,void *data){
    struct wp_layer *v=wl_container_of(l,v,unmap);
    if(v->s->keyboard_layer==v)v->s->keyboard_layer=NULL;
    arrange_layers(v->s);update_layer_focus(v->s);
}
static void layer_destroy(struct wl_listener *l,void *data){
    struct wp_layer *v=wl_container_of(l,v,destroy);struct wp_server *s=v->s;
    if(s->keyboard_layer==v)s->keyboard_layer=NULL;
    wl_list_remove(&v->link);UNLINK(v,map);UNLINK(v,unmap);UNLINK(v,commit);UNLINK(v,destroy);UNLINK(v,popup);
    free(v);arrange_layers(s);update_layer_focus(s);
}
static void new_layer(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,new_layer);struct wlr_layer_surface_v1 *layer=data;
    if(!layer->output){
        if(wl_list_empty(&s->outputs)){wlr_layer_surface_v1_destroy(layer);return;}
        struct wp_output *o=wl_container_of(s->outputs.next,o,link);layer->output=o->output;
    }
    struct wp_layer *v=calloc(1,sizeof(*v));if(!v)return;
    v->s=s;v->layer=layer;
    v->scene_layer=wlr_scene_layer_surface_v1_create(s->layers[layer->pending.layer],layer);
    layer->data=v;wl_list_insert(&s->layer_views,&v->link);
    LISTEN(&layer->surface->events.map,v,map,layer_map);
    LISTEN(&layer->surface->events.unmap,v,unmap,layer_unmap);
    LISTEN(&layer->surface->events.commit,v,commit,layer_commit);
    LISTEN(&layer->events.destroy,v,destroy,layer_destroy);
    LISTEN(&layer->events.new_popup,v,popup,layer_popup);
}
static void request_activation(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,activation);
    struct wlr_xdg_activation_v1_request_activate_event *e=data;
    // wlroots checks the token serial against the originating seat client.
    // Do not switch focus merely because an untrusted client requested it.
    if(e->token->seat!=s->seat)return;
    struct wlr_xdg_toplevel *top=wlr_xdg_toplevel_try_from_wlr_surface(e->surface);
    if(!top)return;
    struct wp_view *v;
    wl_list_for_each(v,&s->views,link)if(v->top==top&&v->mapped){policy_activate(s->policy,v);return;}
}
static void decoration_mode(struct wl_listener *l,void *data){
    struct wp_decoration *d=wl_container_of(l,d,mode);
    if(!d->deco->toplevel->base->initialized)return;
    wlr_xdg_toplevel_decoration_v1_set_mode(d->deco,WLR_XDG_TOPLEVEL_DECORATION_V1_MODE_SERVER_SIDE);
}
static void decoration_commit(struct wl_listener *l,void *data){
    struct wp_decoration *d=wl_container_of(l,d,commit);
    if(d->deco->toplevel->base->initial_commit)decoration_mode(&d->mode,NULL);
}
static void decoration_destroy(struct wl_listener *l,void *data){
    struct wp_decoration *d=wl_container_of(l,d,destroy);UNLINK(d,commit);UNLINK(d,mode);UNLINK(d,destroy);free(d);
}
static void new_decoration(struct wl_listener *l,void *data){
    struct wp_decoration *d=calloc(1,sizeof(*d));if(!d)return;d->deco=data;
    LISTEN(&d->deco->toplevel->base->surface->events.commit,d,commit,decoration_commit);
    LISTEN(&d->deco->events.request_mode,d,mode,decoration_mode);
    LISTEN(&d->deco->events.destroy,d,destroy,decoration_destroy);decoration_mode(&d->mode,NULL);
}
static void cancel_contacts(struct wp_server *,struct wlr_touch *);
#include "lock.inc"
static void layout_change(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,layout_change);if(s->stopping)return;
    struct wlr_box box;wlr_output_layout_get_box(s->layout,NULL,&box);
    if(box.width>0&&box.height>0){
        wlr_scene_rect_set_size(s->background,box.width,box.height);
        wlr_scene_node_set_position(&s->background->node,box.x,box.y);
        policy_output(s->policy,box.width,box.height);
    }
    lock_layout(s);arrange_layers(s);
}
static void output_frame(struct wl_listener *l,void *data){
    struct wp_output *o=wl_container_of(l,o,frame);
    if(!o->scene_output||o->s->stopping)return;
    if(o->s->locked&&o->awaiting&&o->output->commit_seq!=o->lock_seq)o->awaiting=false;
    if(o->s->locked&&!o->protected_frame&&!o->awaiting){
        o->lock_seq=o->output->commit_seq+1;o->awaiting=true;
    }
    if(wlr_scene_output_commit(o->scene_output,NULL)){
        struct timespec now;clock_gettime(CLOCK_MONOTONIC,&now);wlr_scene_output_send_frame_done(o->scene_output,&now);
    }
}
static void output_state(struct wl_listener *l,void *data){
    struct wp_output *o=wl_container_of(l,o,state);struct wlr_output_event_request_state *e=data;
    wlr_output_commit_state(o->output,e->state);
}
static void output_destroy(struct wl_listener *l,void *data){
    struct wp_output *o=wl_container_of(l,o,destroy);
    struct wp_server *s=o->s;
    struct wp_layer *v,*tmp;
    wl_list_for_each_safe(v,tmp,&s->layer_views,link)if(v->layer->output==o->output)wlr_layer_surface_v1_destroy(v->layer);
    UNLINK(o,present);UNLINK(o,frame);UNLINK(o,state);UNLINK(o,destroy);wl_list_remove(&o->link);free(o);
}
static void new_output(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,new_output);struct wlr_output *out=data;
    if(!wlr_output_init_render(out,s->allocator,s->renderer))return;
    struct wlr_output_state state;wlr_output_state_init(&state);wlr_output_state_set_enabled(&state,true);
    struct wlr_output_mode *mode=wlr_output_preferred_mode(out);
    if(mode)wlr_output_state_set_mode(&state,mode);
    wlr_output_state_set_scale(&state,s->scale);
    bool ok=wlr_output_commit_state(out,&state);wlr_output_state_finish(&state);if(!ok)return;
    struct wp_output *o=calloc(1,sizeof(*o));if(!o)return;o->s=s;o->output=out;
    LISTEN(&out->events.present,o,present,presented);
    LISTEN(&out->events.frame,o,frame,output_frame);LISTEN(&out->events.request_state,o,state,output_state);
    LISTEN(&out->events.destroy,o,destroy,output_destroy);wl_list_insert(&s->outputs,&o->link);
    struct wlr_output_layout_output *lo=wlr_output_layout_add_auto(s->layout,out);
    o->scene_output=wlr_scene_output_create(s->scene,out);
    wlr_scene_output_layout_add_output(s->scene_layout,lo,o->scene_output);
    if(!s->arrow_buffer||!wl_list_empty(&s->cursor_mgr->scaled_themes))
        wlr_xcursor_manager_load(s->cursor_mgr,out->scale);
    s->showing_arrow=false;
    arrow(s);
}
static struct wp_view *hit_at(struct wp_server *s,double x,double y,struct wlr_surface **surf,double *sx,double *sy){
    *surf=NULL;
    struct wlr_scene_node *n=wlr_scene_node_at(s->locked?&s->shield->node:&s->desktop->node,x,y,sx,sy);
    if(!n)return NULL;
    if(n->type==WLR_SCENE_NODE_BUFFER){
        struct wlr_scene_buffer *b=wlr_scene_buffer_from_node(n);
        struct wlr_scene_surface *ss=wlr_scene_surface_try_from_buffer(b);if(ss)*surf=ss->surface;
    }
    for(;n;n=n->parent?&n->parent->node:NULL)if(n->data)return n->data;
    return NULL;
}
static struct wp_view *hit(struct wp_server *s,struct wlr_surface **surf,double *sx,double *sy){
    return hit_at(s,s->cursor->x,s->cursor->y,surf,sx,sy);
}
static void pointer_focus(struct wp_server *s,uint32_t time){
    struct wlr_surface *surf;double sx=0,sy=0;hit(s,&surf,&sx,&sy);
    if(surf){
        wlr_seat_pointer_notify_enter(s->seat,surf,sx,sy);wlr_seat_pointer_notify_motion(s->seat,time,sx,sy);
    }else{wlr_seat_pointer_notify_clear_focus(s->seat);arrow(s);}
}
static void motion_common(struct wp_server *s,uint32_t time){
    if(s->seat->drag)wlr_scene_node_set_position(&s->icons->node,s->cursor->x,s->cursor->y);
    if(s->locked){pointer_focus(s,time);return;}
    s->gesturing=policy_motion(s->policy,s->cursor->x,s->cursor->y);
    if(s->gesturing)arrow(s);else pointer_focus(s,time);
}
static void cursor_motion(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,motion);struct wlr_pointer_motion_event *e=data;
    wlr_cursor_move(s->cursor,&e->pointer->base,e->delta_x,e->delta_y);motion_common(s,e->time_msec);
}
static void cursor_absolute(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,absolute);struct wlr_pointer_motion_absolute_event *e=data;
    wlr_cursor_warp_absolute(s->cursor,&e->pointer->base,e->x,e->y);motion_common(s,e->time_msec);
}
static void cursor_button(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,button);struct wlr_pointer_button_event *e=data;
    if(s->locked){pointer_focus(s,e->time_msec);wlr_seat_pointer_notify_button(s->seat,e->time_msec,e->button,e->state);return;}
    unsigned b=e->button==BTN_LEFT?1:e->button==BTN_MIDDLE?2:e->button==BTN_RIGHT?3:0;
    bool pressed=e->state==WL_POINTER_BUTTON_STATE_PRESSED;
    struct wlr_surface *surf=NULL;double sx=0,sy=0;struct wp_view *v=hit(s,&surf,&sx,&sy);
    struct wlr_layer_surface_v1 *layer=surf?wlr_layer_surface_v1_try_from_wlr_surface(wlr_surface_get_root_surface(surf)):NULL;
    bool layer_input=layer&&layer->current.layer>=ZWLR_LAYER_SHELL_V1_LAYER_TOP;
    bool handled=false;
    if(b && (!layer_input || s->gesturing || (!pressed&&e->button<=KEY_MAX&&s->swallowed[e->button])))
        handled=policy_button(s->policy,v,b,pressed,mods(s),s->cursor->x,s->cursor->y);
    if(pressed){
        if(e->button<=KEY_MAX)s->swallowed[e->button]=handled;
        if(handled){s->gesturing=true;arrow(s);return;}
        if(layer_input&&layer->current.keyboard_interactive==ZWLR_LAYER_SURFACE_V1_KEYBOARD_INTERACTIVITY_ON_DEMAND){
            s->keyboard_layer=layer->data;update_layer_focus(s);
        }
        pointer_focus(s,e->time_msec);
    }else{
        bool swallowed=e->button<=KEY_MAX&&s->swallowed[e->button];
        if(e->button<=KEY_MAX)s->swallowed[e->button]=false;
        if(swallowed){s->gesturing=false;pointer_focus(s,e->time_msec);return;}
        if(handled)s->gesturing=false;
    }
    wlr_seat_pointer_notify_button(s->seat,e->time_msec,e->button,e->state);
}
static void cursor_axis(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,axis);struct wlr_pointer_axis_event *e=data;
    if(!s->locked&&!s->keyboard_layer&&e->orientation==WL_POINTER_AXIS_VERTICAL_SCROLL&&policy_scroll(s->policy,mods(s),e->delta,s->cursor->x,s->cursor->y))return;
    wlr_seat_pointer_notify_axis(s->seat,e->time_msec,e->orientation,e->delta,e->delta_discrete,e->source,e->relative_direction);
}
static void cursor_frame(struct wl_listener *l,void *data){struct wp_server *s=wl_container_of(l,s,frame);wlr_seat_pointer_notify_frame(s->seat);}
static void request_cursor(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,request_cursor);struct wlr_seat_pointer_request_set_cursor_event *e=data;
    if(!s->gesturing&&s->seat->pointer_state.focused_client==e->seat_client){
        s->showing_arrow=false;
        wlr_cursor_set_surface(s->cursor,e->surface,e->hotspot_x,e->hotspot_y);
    }
}
static void request_shape(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,request_shape);struct wlr_cursor_shape_manager_v1_request_set_shape_event *e=data;
    if(!s->gesturing&&e->device_type==WLR_CURSOR_SHAPE_MANAGER_V1_DEVICE_TYPE_POINTER&&s->seat->pointer_state.focused_client==e->seat_client){
        const char *name=wlr_cursor_shape_v1_name(e->shape);
        if(!name||!strcmp(name,"default")){arrow(s);return;}
        if(wl_list_empty(&s->cursor_mgr->scaled_themes)){
            struct wp_output *o;
            wl_list_for_each(o,&s->outputs,link)
                wlr_xcursor_manager_load(s->cursor_mgr,o->output->scale);
        }
        s->showing_arrow=false;
        wlr_cursor_set_xcursor(s->cursor,s->cursor_mgr,name);
    }
}
static void selection_request(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,selection);struct wlr_seat_request_set_selection_event *e=data;
    wlr_seat_set_selection(s->seat,e->source,e->serial);
}
static void primary_request(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,primary);struct wlr_seat_request_set_primary_selection_event *e=data;
    wlr_seat_set_primary_selection(s->seat,e->source,e->serial);
}
static void keyboard_key(struct wl_listener *l,void *data){
    struct wp_keyboard *k=wl_container_of(l,k,key);struct wp_server *s=k->s;struct wlr_keyboard_key_event *e=data;
    wlr_seat_set_keyboard(s->seat,k->keyboard);
    uint32_t code=e->keycode;bool handled=false;
    if(e->state==WL_KEYBOARD_KEY_STATE_PRESSED){
        {
#if WLR_HAS_SESSION
            uint32_t m=mods(s);
            unsigned vt=code>=KEY_F1&&code<=KEY_F10?code-KEY_F1+1:code==KEY_F11?11:code==KEY_F12?12:0;
            if(vt&&s->session&&(m&(WLR_MODIFIER_CTRL|WLR_MODIFIER_ALT))==(WLR_MODIFIER_CTRL|WLR_MODIFIER_ALT)){
                handled=wlr_session_change_vt(s->session,vt);
                if(!handled)fprintf(stderr,"AnythingWM: VT switch failed\n");
            }
#endif
            uint32_t xcode=code+8;
            xkb_layout_index_t layout=xkb_state_key_get_layout(k->keyboard->xkb_state,xcode);
            const xkb_keysym_t *syms=NULL;
            int n=xkb_keymap_key_get_syms_by_level(k->keyboard->keymap,xcode,layout,0,&syms);
            for(int i=0;i<n&&!handled&&!s->locked;i++)handled=policy_key(s->policy,xkb_keysym_to_lower(syms[i]),wlr_keyboard_get_modifiers(k->keyboard),s->keyboard_layer!=NULL);
        }
        if(code<=KEY_MAX)k->swallowed[code]=handled;
    }else if(code<=KEY_MAX){handled=k->swallowed[code];k->swallowed[code]=false;}
    if(!handled)wlr_seat_keyboard_notify_key(s->seat,e->time_msec,code,e->state);
}
static void keyboard_modifiers(struct wl_listener *l,void *data){
    struct wp_keyboard *k=wl_container_of(l,k,modifiers);
    wlr_seat_set_keyboard(k->s->seat,k->keyboard);wlr_seat_keyboard_notify_modifiers(k->s->seat,&k->keyboard->modifiers);
}
#include "input.inc"
static void update_caps(struct wp_server *s){
    if(s->stopping)return;
    uint32_t caps=0;
    if(!wl_list_empty(&s->keyboards))caps|=WL_SEAT_CAPABILITY_KEYBOARD;
    struct wp_pointer *p;wl_list_for_each(p,&s->pointers,link)caps|=p->touch?WL_SEAT_CAPABILITY_TOUCH:WL_SEAT_CAPABILITY_POINTER;
    wlr_seat_set_capabilities(s->seat,caps);
}
static void keyboard_destroy(struct wl_listener *l,void *data){
    struct wp_keyboard *k=wl_container_of(l,k,destroy);struct wp_server *s=k->s;
    UNLINK(k,key);UNLINK(k,modifiers);UNLINK(k,destroy);
    wl_list_remove(&k->link);
    if(!s->stopping&&wlr_seat_get_keyboard(s->seat)==k->keyboard){
        struct wp_keyboard *other=NULL;
        if(!wl_list_empty(&s->keyboards))other=wl_container_of(s->keyboards.next,other,link);
        wlr_seat_set_keyboard(s->seat,other?other->keyboard:NULL);
    }
    free(k);update_caps(s);
}
static void pointer_destroy(struct wl_listener *l,void *data){
    struct wp_pointer *p=wl_container_of(l,p,destroy);struct wp_server *s=p->s;
    if(p->touch&&!s->stopping)cancel_contacts(s,p->touch);
    UNLINK(p,destroy);wl_list_remove(&p->link);free(p);update_caps(s);
}
static void attach_input(struct wp_server *s,struct wlr_input_device *device){
    if(device->type==WLR_INPUT_DEVICE_KEYBOARD){
        struct wlr_keyboard *keyboard=wlr_keyboard_from_input_device(device);
        struct wp_keyboard *k=calloc(1,sizeof(*k));if(!k)return;k->s=s;k->keyboard=keyboard;
        // A shared immutable keymap, but independent modifier state per device.
        // Virtual keyboards receive their map from the protocol client.
        if(!wlr_input_device_get_virtual_keyboard(device)){
            if(!s->physical_map){
                struct xkb_context *ctx=xkb_context_new(XKB_CONTEXT_NO_FLAGS);
                if(ctx){
                    s->physical_map=xkb_keymap_new_from_names(ctx,NULL,XKB_KEYMAP_COMPILE_NO_FLAGS);
                    xkb_context_unref(ctx);
                }
            }
            if(!s->physical_map||!wlr_keyboard_set_keymap(keyboard,s->physical_map)){
                free(k);return;
            }
        }
        reclaim_later(s);
        wlr_keyboard_set_repeat_info(keyboard,25,600);
        LISTEN(&keyboard->events.key,k,key,keyboard_key);LISTEN(&keyboard->events.modifiers,k,modifiers,keyboard_modifiers);
        LISTEN(&keyboard->base.events.destroy,k,destroy,keyboard_destroy);wl_list_insert(&s->keyboards,&k->link);
        wlr_seat_set_keyboard(s->seat,keyboard);update_layer_focus(s);
    }else if(device->type==WLR_INPUT_DEVICE_POINTER||device->type==WLR_INPUT_DEVICE_TOUCH||device->type==WLR_INPUT_DEVICE_TABLET){
        struct wp_pointer *p=calloc(1,sizeof(*p));if(!p)return;p->s=s;
        if(device->type==WLR_INPUT_DEVICE_TOUCH)p->touch=wlr_touch_from_input_device(device);
        if(device->type==WLR_INPUT_DEVICE_TABLET)device->data=wlr_tablet_create(s->tablets,s->seat,device);
        wlr_cursor_attach_input_device(s->cursor,device);
        LISTEN(&device->events.destroy,p,destroy,pointer_destroy);wl_list_insert(&s->pointers,&p->link);
    }
    update_caps(s);
}
static void new_input(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,new_input);attach_input(s,data);
}
// Virtual input is intentionally unavailable to normal session clients.
// The inherited-FD integration harness is its sole opt-in.
static void test_keyboard(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,test_keyboard);
    struct wlr_virtual_keyboard_v1 *v=data;attach_input(s,&v->keyboard.base);
}
static void test_pointer(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,test_pointer);
    struct wlr_virtual_pointer_v1_new_pointer_event *e=data;attach_input(s,&e->new_pointer->pointer.base);
}

static bool opt(const char *key){const char *v=getenv(key);return v&&strcmp(v,"1")==0;}
static void preferred_scale(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,scale_surface);
    wlr_fractional_scale_v1_notify_scale(data,s->scale);
}
static void start_drag(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,drag_request);
    struct wlr_seat_request_start_drag_event *e=data;
    struct wlr_touch_point *point=NULL;
    if(s->locked){if(e->drag->source)wlr_data_source_destroy(e->drag->source);return;}
    if(wlr_seat_validate_pointer_grab_serial(s->seat,e->origin,e->serial))
        wlr_seat_start_pointer_drag(s->seat,e->drag,e->serial);
    else if(wlr_seat_validate_touch_grab_serial(s->seat,e->origin,e->serial,&point))
        wlr_seat_start_touch_drag(s->seat,e->drag,e->serial,point);
    else if(e->drag->source)wlr_data_source_destroy(e->drag->source);
}
struct wp_server *wp_create(void *policy,int inherited_fd){
    wlr_log_init(getenv("ANYTHINGWM_DEBUG")?WLR_DEBUG:WLR_ERROR,NULL);
    struct wp_server *s=calloc(1,sizeof(*s));if(!s)return NULL;
    s->policy=policy;wl_list_init(&s->outputs);wl_list_init(&s->keyboards);wl_list_init(&s->pointers);wl_list_init(&s->views);wl_list_init(&s->layer_views);
    s->display=wl_display_create();if(!s->display)goto fail;
    struct wl_event_loop *loop=wl_display_get_event_loop(s->display);
    s->backend=wlr_backend_autocreate(loop,&s->session);if(!s->backend)goto fail;
    s->renderer=wlr_renderer_autocreate(s->backend);if(!s->renderer)goto fail;
    if(!wlr_renderer_init_wl_display(s->renderer,s->display))goto fail;
    s->allocator=wlr_allocator_autocreate(s->backend,s->renderer);if(!s->allocator)goto fail;
    struct wlr_compositor *compositor=wlr_compositor_create(s->display,5,s->renderer);
    if(!compositor||!wlr_subcompositor_create(s->display)||
       !wlr_data_device_manager_create(s->display)||!wlr_primary_selection_v1_device_manager_create(s->display))goto fail;
    s->scale=1.0f;
    const char *scale=getenv("ANYTHINGWM_SCALE");
    if(scale){char *end=NULL;float n=strtof(scale,&end);if(*end||!(n>=0.5f&&n<=4.0f)){fprintf(stderr,"Invalid ANYTHINGWM_SCALE\n");goto fail;}s->scale=n;}
    if(!wlr_fractional_scale_manager_v1_create(s->display,1))goto fail;
    LISTEN(&compositor->events.new_surface,s,scale_surface,preferred_scale);
    if(opt("ANYTHINGWM_CAPTURE")&&!wlr_screencopy_manager_v1_create(s->display))goto fail;
    s->layout=wlr_output_layout_create(s->display);s->scene=wlr_scene_create();
    if(!s->layout||!s->scene)goto fail;
    s->scene_layout=wlr_scene_attach_output_layout(s->scene,s->layout);if(!s->scene_layout)goto fail;
    if(!wlr_xdg_output_manager_v1_create(s->display,s->layout)||!wlr_viewporter_create(s->display))goto fail;
    wl_list_init(&s->lock_views);
    s->desktop=wlr_scene_tree_create(&s->scene->tree);
    s->shield=wlr_scene_tree_create(&s->scene->tree);
    if(!s->desktop||!s->shield)goto fail;
    const float bg[4]={0,0,0,1};
    s->black=wlr_scene_rect_create(s->shield,1,1,bg);
    if(!s->black)goto fail;
    wlr_scene_node_set_enabled(&s->shield->node,false);
    if(opt("ANYTHINGWM_LOCK")){
        struct wlr_session_lock_manager_v1 *manager=wlr_session_lock_manager_v1_create(s->display);
        if(!manager)goto fail;
        LISTEN(&manager->events.new_lock,s,new_lock,new_lock);
    }
    s->background=wlr_scene_rect_create(s->desktop,1,1,bg);
    s->layers[0]=wlr_scene_tree_create(s->desktop);s->layers[1]=wlr_scene_tree_create(s->desktop);
    s->windows=wlr_scene_tree_create(s->desktop);
    s->outline_tree=wlr_scene_tree_create(s->desktop);
    for(int i=0;i<4;i++)s->outline[i]=wlr_scene_rect_create(s->outline_tree,1,1,bg);
    wlr_scene_node_set_enabled(&s->outline_tree->node,false);
    s->layers[2]=wlr_scene_tree_create(s->desktop);s->layers[3]=wlr_scene_tree_create(s->desktop);
    s->cursor=wlr_cursor_create();s->cursor_mgr=wlr_xcursor_manager_create(NULL,24);
    if(!s->cursor||!s->cursor_mgr)goto fail;
    const char *theme=getenv("XCURSOR_THEME");
    if(!theme||!*theme)s->arrow_buffer=make_arrow();
    wlr_cursor_attach_output_layout(s->cursor,s->layout);
    s->seat=wlr_seat_create(s->display,"seat0");if(!s->seat)goto fail;
    s->icons=wlr_scene_tree_create(&s->scene->tree);
    s->tablets=wlr_tablet_v2_create(s->display);
    if(!s->icons||!s->tablets)goto fail;
    wlr_scene_node_raise_to_top(&s->shield->node);
    attach_extra(s);
    LISTEN(&s->seat->events.request_start_drag,s,drag_request,start_drag);
    if(opt("ANYTHINGWM_XWAYLAND")&&inherited_fd<0){
#if AWM_X11
        s->xwayland=wlr_xwayland_create(s->display,compositor,true);
        if(!s->xwayland){fprintf(stderr,"Cannot start XWayland\n");goto fail;}
        wlr_xwayland_set_seat(s->xwayland,s->seat);
        LISTEN(&s->xwayland->events.new_surface,s,xnew,xnew);
#else
        fprintf(stderr,"Rebuild wlroots with XWayland and install XCB utility headers.\n");goto fail;
#endif
    }
    struct wlr_xdg_shell *xdg=wlr_xdg_shell_create(s->display,3);
    struct wlr_layer_shell_v1 *layers=wlr_layer_shell_v1_create(s->display,4);
    struct wlr_xdg_decoration_manager_v1 *decor=wlr_xdg_decoration_manager_v1_create(s->display);
    struct wlr_cursor_shape_manager_v1 *shape=wlr_cursor_shape_manager_v1_create(s->display,1);
    struct wlr_xdg_activation_v1 *activation=wlr_xdg_activation_v1_create(s->display);
    if(!xdg||!layers||!decor||!shape||!activation)goto fail;
    LISTEN(&activation->events.request_activate,s,activation,request_activation);
    LISTEN(&s->backend->events.new_output,s,new_output,new_output);LISTEN(&s->layout->events.change,s,layout_change,layout_change);
    LISTEN(&s->backend->events.new_input,s,new_input,new_input);
    LISTEN(&xdg->events.new_toplevel,s,new_toplevel,new_toplevel);LISTEN(&xdg->events.new_popup,s,new_popup,new_popup);
    LISTEN(&layers->events.new_surface,s,new_layer,new_layer);LISTEN(&decor->events.new_toplevel_decoration,s,new_decoration,new_decoration);
    LISTEN(&s->cursor->events.motion,s,motion,cursor_motion);LISTEN(&s->cursor->events.motion_absolute,s,absolute,cursor_absolute);
    LISTEN(&s->cursor->events.button,s,button,cursor_button);LISTEN(&s->cursor->events.axis,s,axis,cursor_axis);LISTEN(&s->cursor->events.frame,s,frame,cursor_frame);
    LISTEN(&s->seat->events.request_set_cursor,s,request_cursor,request_cursor);LISTEN(&shape->events.request_set_shape,s,request_shape,request_shape);
    LISTEN(&s->seat->events.request_set_selection,s,selection,selection_request);LISTEN(&s->seat->events.request_set_primary_selection,s,primary,primary_request);
    if(inherited_fd>=0){
        s->inherited_test=true;
        struct wlr_virtual_keyboard_manager_v1 *vk=wlr_virtual_keyboard_manager_v1_create(s->display);
        struct wlr_virtual_pointer_manager_v1 *vp=wlr_virtual_pointer_manager_v1_create(s->display);
        if(!vk||!vp)goto fail;
        LISTEN(&vk->events.new_virtual_keyboard,s,test_keyboard,test_keyboard);
        LISTEN(&vp->events.new_virtual_pointer,s,test_pointer,test_pointer);
        if(!wl_client_create(s->display,inherited_fd)){fprintf(stderr,"AnythingWM: cannot attach test client FD\n");goto fail;}
    }else{
        s->socket=wl_display_add_socket_auto(s->display);
        if(!s->socket){fprintf(stderr,"AnythingWM: cannot create Wayland socket (check XDG_RUNTIME_DIR)\n");goto fail;}
    }
#ifdef __GLIBC__
    s->trim_timer=wl_event_loop_add_timer(loop,trim_idle,s);
#endif
    s->menu_timer=wl_event_loop_add_timer(loop,menu_tick,s);
    s->sigint=wl_event_loop_add_signal(loop,SIGINT,stop_signal,s);
    s->sigterm=wl_event_loop_add_signal(loop,SIGTERM,stop_signal,s);
    if(!s->menu_timer||!s->sigint||!s->sigterm)goto fail;
    return s;
fail:wp_destroy(s);return NULL;
}
bool wp_test_attach(struct wp_server *s,int fd){
    return s->inherited_test && fd>=3 && wl_client_create(s->display,fd)!=NULL;
}
int wp_run(struct wp_server *s){
    if(!wlr_backend_start(s->backend))return 1;
    if(s->socket)setenv("WAYLAND_DISPLAY",s->socket,1);
    setenv("XDG_SESSION_TYPE","wayland",1);
    // Don't leak the nested parent X11 display into launched apps.
    unsetenv("DISPLAY");
#if AWM_X11
    if(s->xwayland)setenv("DISPLAY",s->xwayland->display_name,1);
#endif
    setenv("XDG_CURRENT_DESKTOP","AnythingWM",1);
    printf("AnythingWM ready: WAYLAND_DISPLAY=%s\n",s->socket?s->socket:"(test inherited client)");fflush(stdout);
    policy_started(s->policy);
    reclaim_later(s);
    wl_display_run(s->display);
    return 0;
}
void wp_destroy(struct wp_server *s){
    if(!s)return;
    s->stopping=true;
    if(s->new_lock.notify)UNLINK(s,new_lock);
#if AWM_X11
    if(s->xwayland){UNLINK(s,xnew);wlr_xwayland_destroy(s->xwayland);}
#endif
    if(s->display)wl_display_destroy_clients(s->display);
    if(s->trim_timer)wl_event_source_remove(s->trim_timer);
    if(s->menu_timer)wl_event_source_remove(s->menu_timer);
    if(s->sigint)wl_event_source_remove(s->sigint);
    if(s->sigterm)wl_event_source_remove(s->sigterm);
    if(s->scene)wlr_scene_node_destroy(&s->scene->tree.node);
    if(s->cursor)wlr_cursor_destroy(s->cursor);
    if(s->arrow_buffer)wlr_buffer_drop(s->arrow_buffer);
    if(s->cursor_mgr)wlr_xcursor_manager_destroy(s->cursor_mgr);
    if(s->physical_map)xkb_keymap_unref(s->physical_map);
    if(s->allocator)wlr_allocator_destroy(s->allocator);
    if(s->renderer)wlr_renderer_destroy(s->renderer);
    if(s->backend)wlr_backend_destroy(s->backend);
    if(s->layout)wlr_output_layout_destroy(s->layout);
    if(s->display)wl_display_destroy(s->display);
    free(s);
}
