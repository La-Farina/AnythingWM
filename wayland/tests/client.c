/* Native Wayland protocol integration test: xdg-shell, layer-shell and test-only virtual input. */
#define _GNU_SOURCE
#include <assert.h>
#include <stdbool.h>
#include <fcntl.h>
#include <linux/input-event-codes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#include <wayland-client.h>
#include <xkbcommon/xkbcommon.h>
#include "xdg-client.h"
#include "lock-client.h"
#include "deco-client.h"
static struct ext_session_lock_manager_v1 *locks;
static struct zxdg_decoration_manager_v1 *decor;
static struct wl_output *out;
static bool locked, capture, scale, tablet;
static void granted(void *a,struct ext_session_lock_v1 *obj){locked=true;}
static void denied(void *a,struct ext_session_lock_v1 *obj){abort();}
static const struct ext_session_lock_v1_listener lk={.locked=granted,.finished=denied};
#include "layer-client.h"
#include "vk-client.h"
#include "vp-client.h"

static struct wl_display *d;
static struct wl_compositor *comp;
static struct wl_shm *shm;
static struct wl_seat *seat;
static struct xdg_wm_base *xdg;
static struct zwlr_layer_shell_v1 *layers;
static struct zwp_virtual_keyboard_manager_v1 *vkm;
static struct zwlr_virtual_pointer_manager_v1 *vpm;
static struct zwp_virtual_keyboard_v1 *vk;
static struct zwlr_virtual_pointer_v1 *vp;
static struct wl_surface *focused;
static struct wl_keyboard *keyboard;
static struct wl_pointer *pointer;
static int click_down,click_up,keys_received;
static uint32_t super,alt,shift,tick=1;
struct window{
    struct wl_surface *surface;
    struct zxdg_toplevel_decoration_v1 *dec;
    struct xdg_surface *xdg;
    struct xdg_toplevel *top;
    int w,h,pending_w,pending_h,configures,closed;
};
static void release(void *data,struct wl_buffer *b){wl_buffer_destroy(b);}
static const struct wl_buffer_listener buffer_listener={.release=release};
static void paint(struct wl_surface *surface,int w,int h){
    assert(w>0&&h>0&&w<4000&&h<4000);
    size_t bytes=(size_t)w*h*4;int fd=memfd_create("wanythingwm-smoke-buffer",MFD_CLOEXEC);assert(fd>=0);
    assert(ftruncate(fd,bytes)==0);uint32_t *mem=mmap(NULL,bytes,PROT_WRITE|PROT_READ,MAP_SHARED,fd,0);assert(mem!=MAP_FAILED);
    for(size_t i=0;i<bytes/4;i++)mem[i]=0x4c729b;
    struct wl_shm_pool *pool=wl_shm_create_pool(shm,fd,bytes);
    struct wl_buffer *b=wl_shm_pool_create_buffer(pool,0,w,h,w*4,WL_SHM_FORMAT_XRGB8888);
    wl_shm_pool_destroy(pool);munmap(mem,bytes);close(fd);wl_buffer_add_listener(b,&buffer_listener,NULL);
    wl_surface_attach(surface,b,0,0);wl_surface_damage(surface,0,0,w,h);wl_surface_commit(surface);
}
static void shield_configure(void *data,struct ext_session_lock_surface_v1 *obj,uint32_t serial,uint32_t w,uint32_t h){
    ext_session_lock_surface_v1_ack_configure(obj,serial);paint(data,w,h);
}
static const struct ext_session_lock_surface_v1_listener shield={.configure=shield_configure};
static void surface_configure(void *data,struct xdg_surface *surf,uint32_t serial){
    struct window *w=data;xdg_surface_ack_configure(surf,serial);
    if(w->pending_w>0)w->w=w->pending_w;if(w->pending_h>0)w->h=w->pending_h;
    w->configures++;paint(w->surface,w->w,w->h);
}
static void top_configure(void *data,struct xdg_toplevel *top,int32_t w,int32_t h,struct wl_array *states){
    struct window *v=data;v->pending_w=w;v->pending_h=h;
}
static void top_close(void *data,struct xdg_toplevel *top){((struct window*)data)->closed=1;}
static const struct xdg_surface_listener sl={.configure=surface_configure};
static const struct xdg_toplevel_listener tl={.configure=top_configure,.close=top_close};
static void ping(void *data,struct xdg_wm_base *base,uint32_t serial){xdg_wm_base_pong(base,serial);}
static const struct xdg_wm_base_listener xl={.ping=ping};
static void keymap(void *data,struct wl_keyboard *k,uint32_t f,int fd,uint32_t size){close(fd);}
static void enter(void *data,struct wl_keyboard *k,uint32_t serial,struct wl_surface *s,struct wl_array *keys){focused=s;}
static void leave(void *data,struct wl_keyboard *k,uint32_t serial,struct wl_surface *s){if(focused==s)focused=NULL;}
static void key(void *data,struct wl_keyboard *k,uint32_t serial,uint32_t time,uint32_t code,uint32_t state){if(state==WL_KEYBOARD_KEY_STATE_PRESSED)keys_received++;}
static void modifiers(void *data,struct wl_keyboard *k,uint32_t serial,uint32_t dep,uint32_t lat,uint32_t lock,uint32_t group){}
static void repeat(void *data,struct wl_keyboard *k,int32_t rate,int32_t delay){}
static const struct wl_keyboard_listener kl={.keymap=keymap,.enter=enter,.leave=leave,.key=key,.modifiers=modifiers,.repeat_info=repeat};
static void penter(void *data,struct wl_pointer *p,uint32_t serial,struct wl_surface *s,wl_fixed_t x,wl_fixed_t y){}
static void pleave(void *data,struct wl_pointer *p,uint32_t serial,struct wl_surface *s){}
static void pmotion(void *data,struct wl_pointer *p,uint32_t time,wl_fixed_t x,wl_fixed_t y){}
static void pbutton(void *data,struct wl_pointer *p,uint32_t serial,uint32_t time,uint32_t b,uint32_t state){if(b==BTN_LEFT){if(state==WL_POINTER_BUTTON_STATE_PRESSED)click_down++;else click_up++;}}
static void paxis(void *data,struct wl_pointer *p,uint32_t time,uint32_t axis,wl_fixed_t value){}
static void pframe(void *data,struct wl_pointer *p){}
static void psource(void *data,struct wl_pointer *p,uint32_t source){}
static void pstop(void *data,struct wl_pointer *p,uint32_t time,uint32_t axis){}
static void pdiscrete(void *data,struct wl_pointer *p,uint32_t axis,int32_t value){}
static const struct wl_pointer_listener pl={.enter=penter,.leave=pleave,.motion=pmotion,.button=pbutton,.axis=paxis,.frame=pframe,.axis_source=psource,.axis_stop=pstop,.axis_discrete=pdiscrete};
static void capabilities(void *data,struct wl_seat *s,uint32_t caps){
    if((caps&WL_SEAT_CAPABILITY_KEYBOARD)&&!keyboard){keyboard=wl_seat_get_keyboard(s);wl_keyboard_add_listener(keyboard,&kl,NULL);}
    if((caps&WL_SEAT_CAPABILITY_POINTER)&&!pointer){pointer=wl_seat_get_pointer(s);wl_pointer_add_listener(pointer,&pl,NULL);}
}
static void seat_name(void *data,struct wl_seat *s,const char *name){}
static const struct wl_seat_listener seat_listener={.capabilities=capabilities,.name=seat_name};
static void global(void *data,struct wl_registry *r,uint32_t id,const char *name,uint32_t version){
#define BIND(type,var,v) if(!strcmp(name,#type)){var=wl_registry_bind(r,id,&type##_interface,version<(v)?version:(v));return;}
    BIND(wl_output,out,1);BIND(ext_session_lock_manager_v1,locks,1);BIND(zxdg_decoration_manager_v1,decor,1);
    if(!strcmp(name,"zwlr_screencopy_manager_v1"))capture=true;
    if(!strcmp(name,"wp_fractional_scale_manager_v1"))scale=true;
    if(!strcmp(name,"zwp_tablet_manager_v2"))tablet=true;
    BIND(wl_compositor,comp,4);BIND(wl_shm,shm,1);BIND(wl_seat,seat,5);BIND(xdg_wm_base,xdg,1);
    BIND(zwlr_layer_shell_v1,layers,4);BIND(zwp_virtual_keyboard_manager_v1,vkm,1);BIND(zwlr_virtual_pointer_manager_v1,vpm,2);
#undef BIND
}
static void remove_global(void *data,struct wl_registry *r,uint32_t id){}
static const struct wl_registry_listener rl={.global=global,.global_remove=remove_global};
static void sync_all(void){
    for(int i=0;i<5;i++){assert(wl_display_roundtrip(d)>=0);usleep(20000);}
}
static void make_window(struct window *w){
    memset(w,0,sizeof(*w));w->w=300;w->h=200;w->surface=wl_compositor_create_surface(comp);
    w->xdg=xdg_wm_base_get_xdg_surface(xdg,w->surface);w->top=xdg_surface_get_toplevel(w->xdg);
    xdg_surface_add_listener(w->xdg,&sl,w);xdg_toplevel_add_listener(w->top,&tl,w);
    w->dec=zxdg_decoration_manager_v1_get_toplevel_decoration(decor,w->top);
    zxdg_toplevel_decoration_v1_set_mode(w->dec,ZXDG_TOPLEVEL_DECORATION_V1_MODE_SERVER_SIDE);
    xdg_toplevel_set_maximized(w->top);
    wl_surface_commit(w->surface);sync_all();assert(w->configures>=1);
}
static void destroy_window(struct window *w){zxdg_toplevel_decoration_v1_destroy(w->dec);xdg_toplevel_destroy(w->top);xdg_surface_destroy(w->xdg);wl_surface_destroy(w->surface);sync_all();}
static void set_mods(uint32_t m){zwp_virtual_keyboard_v1_modifiers(vk,m,0,0,0);}
static void shortcut(uint32_t mods,uint32_t code){
    set_mods(mods);zwp_virtual_keyboard_v1_key(vk,tick++,code,WL_KEYBOARD_KEY_STATE_PRESSED);
    zwp_virtual_keyboard_v1_key(vk,tick++,code,WL_KEYBOARD_KEY_STATE_RELEASED);set_mods(0);sync_all();
}
static void move(int x,int y){zwlr_virtual_pointer_v1_motion_absolute(vp,tick++,x,y,1280,720);zwlr_virtual_pointer_v1_frame(vp);sync_all();}
static void button(uint32_t b,bool press){zwlr_virtual_pointer_v1_button(vp,tick++,b,press?1:0);zwlr_virtual_pointer_v1_frame(vp);sync_all();}
static void expect(struct window *w,int width,int height){
    if(w->w!=width||w->h!=height){fprintf(stderr,"Expected %dx%d, got %dx%d (%d configures)\n",width,height,w->w,w->h,w->configures);abort();}
}
static void layer_configure(void *data,struct zwlr_layer_surface_v1 *l,uint32_t serial,uint32_t w,uint32_t h){
    zwlr_layer_surface_v1_ack_configure(l,serial);paint(data,w,h);
}
static void layer_closed(void *data,struct zwlr_layer_surface_v1 *l){}
static const struct zwlr_layer_surface_v1_listener ll={.configure=layer_configure,.closed=layer_closed};
int main(int argc,char **argv){
    assert(argc==2);
    d=wl_display_connect(NULL);assert(d);struct wl_registry *r=wl_display_get_registry(d);wl_registry_add_listener(r,&rl,NULL);sync_all();
    assert(comp&&shm&&xdg&&seat&&layers&&vkm&&vpm);
    xdg_wm_base_add_listener(xdg,&xl,NULL);wl_seat_add_listener(seat,&seat_listener,NULL);
    vk=zwp_virtual_keyboard_manager_v1_create_virtual_keyboard(vkm,seat);vp=zwlr_virtual_pointer_manager_v1_create_virtual_pointer(vpm,seat);
    struct xkb_context *ctx=xkb_context_new(XKB_CONTEXT_NO_FLAGS);struct xkb_keymap *map=xkb_keymap_new_from_names(ctx,NULL,XKB_KEYMAP_COMPILE_NO_FLAGS);
    assert(map);super=1u<<xkb_keymap_mod_get_index(map,"Mod4");alt=1u<<xkb_keymap_mod_get_index(map,"Mod1");shift=1u<<xkb_keymap_mod_get_index(map,"Shift");
    char *km=xkb_keymap_get_as_string(map,XKB_KEYMAP_FORMAT_TEXT_V1);int fd=memfd_create("wanythingwm-keymap",MFD_CLOEXEC);assert(fd>=0);
    size_t size=strlen(km)+1;assert(write(fd,km,size)==(ssize_t)size);lseek(fd,0,SEEK_SET);
    zwp_virtual_keyboard_v1_keymap(vk,WL_KEYBOARD_KEYMAP_FORMAT_XKB_V1,fd,size);close(fd);free(km);xkb_keymap_unref(map);xkb_context_unref(ctx);sync_all();
    assert(keyboard&&pointer);
    if(!strcmp(argv[1],"--menu-driver")){
        puts("READY");fflush(stdout);
        if(getchar()==EOF){wl_display_disconnect(d);return 0;}
        shortcut(0,KEY_ENTER);puts("ENTER");fflush(stdout);
        (void)getchar();wl_display_disconnect(d);return 0;
    }
    struct window a,b,c;
    make_window(&a);expect(&a,1260,700);
    make_window(&b);expect(&a,699,700);expect(&b,549,700);assert(focused==b.surface);
    set_mods(super);move(900,200);button(BTN_LEFT,true);move(100,200);button(BTN_LEFT,false);set_mods(0);sync_all();
    expect(&b,699,700);expect(&a,549,700);assert(focused==b.surface);
    set_mods(super);move(100,200);button(BTN_LEFT,true);move(900,200);button(BTN_LEFT,false);set_mods(0);sync_all();
    expect(&a,699,700);expect(&b,549,700);
    move(100,100);button(BTN_LEFT,true);button(BTN_LEFT,false);assert(focused==a.surface);assert(click_down==1&&click_up==1);
    shortcut(super,KEY_TAB);assert(focused==b.surface);
    shortcut(alt|shift,KEY_2);expect(&a,1260,700);assert(focused==a.surface);
    shortcut(alt,KEY_2);expect(&b,1260,700);assert(focused==b.surface);
    shortcut(super,KEY_4);expect(&a,1280,720);expect(&b,1280,720);
    shortcut(super,KEY_2);expect(&a,300,200);expect(&b,300,200);
    // Actual float resize, independent of Canva geometry.
    shortcut(super,KEY_TAB);
    set_mods(super);move(550,300);button(BTN_RIGHT,true);move(600,340);button(BTN_RIGHT,false);set_mods(0);sync_all();
    assert((a.w==350&&a.h==240)||(b.w==350&&b.h==240));
    shortcut(super,KEY_1);expect(&a,300,200);expect(&b,300,200);
    set_mods(super);zwlr_virtual_pointer_v1_axis(vp,tick++,WL_POINTER_AXIS_VERTICAL_SCROLL,wl_fixed_from_int(-15));zwlr_virtual_pointer_v1_frame(vp);set_mods(0);sync_all();expect(&a,376,251); // 304x204 outer * 1.25, less 4-pixel border
    shortcut(super,KEY_0);shortcut(super,KEY_HOME);expect(&a,300,200);
    // Draw region with a real virtual pointer. The configured region chooser
    // outputs a marker-touch command. A third real toplevel consumes the region.
    set_mods(super);move(100,100);button(BTN_RIGHT,true);move(500,400);button(BTN_RIGHT,false);set_mods(0);
    for(int i=0;i<30&&access(argv[1],F_OK)!=0;i++)sync_all();
    assert(access(argv[1],F_OK)==0);
    make_window(&c);expect(&c,396,296);
    shortcut(super,KEY_Q);assert(c.closed);destroy_window(&c);
    shortcut(super,KEY_N);shortcut(alt,KEY_1);shortcut(alt|shift,KEY_2);shortcut(alt,KEY_2);
    shortcut(super,KEY_Y);shortcut(super,KEY_D);
    // A native exclusive layer (like a launcher) accepts keyboard focus then
    // hands it back when destroyed. Verify that a normal key reaches it.
    struct wl_surface *ls=wl_compositor_create_surface(comp);
    struct zwlr_layer_surface_v1 *layer=zwlr_layer_shell_v1_get_layer_surface(layers,ls,NULL,ZWLR_LAYER_SHELL_V1_LAYER_OVERLAY,"wanythingwm-test-menu");
    zwlr_layer_surface_v1_add_listener(layer,&ll,ls);zwlr_layer_surface_v1_set_size(layer,250,80);
    zwlr_layer_surface_v1_set_anchor(layer,ZWLR_LAYER_SURFACE_V1_ANCHOR_TOP);
    zwlr_layer_surface_v1_set_keyboard_interactivity(layer,ZWLR_LAYER_SURFACE_V1_KEYBOARD_INTERACTIVITY_EXCLUSIVE);
    wl_surface_commit(ls);sync_all();assert(focused==ls);int before=keys_received;shortcut(0,KEY_ESC);assert(keys_received==before+1);
    zwlr_layer_surface_v1_destroy(layer);wl_surface_destroy(ls);sync_all();assert(focused==b.surface||focused==a.surface);
    assert(locks&&out&&capture&&scale&&tablet);
    struct ext_session_lock_v1 *lock=ext_session_lock_manager_v1_lock(locks);
    ext_session_lock_v1_add_listener(lock,&lk,NULL);
    struct wl_surface *guard=wl_compositor_create_surface(comp);
    struct ext_session_lock_surface_v1 *lock_view=ext_session_lock_v1_get_lock_surface(lock,guard,out);
    ext_session_lock_surface_v1_add_listener(lock_view,&shield,guard);
    sync_all();assert(locked && focused==guard);
    shortcut(super,KEY_Q);assert(!b.closed&&!a.closed&&focused==guard);
    ext_session_lock_v1_unlock_and_destroy(lock);sync_all();
    assert(focused==b.surface||focused==a.surface);
    ext_session_lock_surface_v1_destroy(lock_view);wl_surface_destroy(guard);
    destroy_window(&b);destroy_window(&a);zwlr_virtual_pointer_v1_destroy(vp);zwp_virtual_keyboard_v1_destroy(vk);sync_all();
    wl_display_disconnect(d);puts("AnythingWM real-client/configure/input/layer/region smoke passed");return 0;
}
