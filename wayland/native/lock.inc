// Experimental ext-session-lock-v1. The normal scene is a single subtree.
// Do not acknowledge the lock until every enabled output presents a lock frame.
struct lock_view {
    struct wp_server *s;
    struct wlr_session_lock_surface_v1 *surface;
    struct wlr_scene_tree *tree;
    struct wl_listener map,destroy;
    struct wl_list link;
    int w,h;
};
static void lock_layout(struct wp_server *s){
    if(!s->locked)return;
    struct wlr_box box;
    wlr_output_layout_get_box(s->layout,NULL,&box);
    wlr_scene_rect_set_size(s->black,box.width>0?box.width:1,box.height>0?box.height:1);
    wlr_scene_node_set_position(&s->black->node,box.x,box.y);
    struct lock_view *v;
    wl_list_for_each(v,&s->lock_views,link){
        wlr_output_layout_get_box(s->layout,v->surface->output,&box);
        if(box.width<=0||box.height<=0)continue;
        wlr_scene_node_set_position(&v->tree->node,box.x,box.y);
        if(box.width!=v->w||box.height!=v->h){
            v->w=box.width;v->h=box.height;
            wlr_session_lock_surface_v1_configure(v->surface,v->w,v->h);
        }
    }
}
static void lock_map(struct wl_listener *l,void *data){
    struct lock_view *v=wl_container_of(l,v,map);
    if(v->s->locked&&v->s->lock)keyboard_enter(v->s,v->surface->surface);
}
static void lock_surface_gone(struct wl_listener *l,void *data){
    struct lock_view *v=wl_container_of(l,v,destroy);
    UNLINK(v,map);UNLINK(v,destroy);wl_list_remove(&v->link);
    wlr_scene_node_destroy(&v->tree->node);free(v);
}
static void lock_surface(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,lock_surface);
    struct lock_view *v=calloc(1,sizeof(*v));if(!v)return;
    v->s=s;v->surface=data;
    v->tree=wlr_scene_subsurface_tree_create(s->shield,v->surface->surface);
    if(!v->tree){free(v);return;}
    wl_list_insert(&s->lock_views,&v->link);
    LISTEN(&v->surface->surface->events.map,v,map,lock_map);
    LISTEN(&v->surface->events.destroy,v,destroy,lock_surface_gone);
    lock_layout(s);
}
static void lock_destroy(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,lock_destroy);
    UNLINK(s,lock_destroy);UNLINK(s,unlock);UNLINK(s,lock_surface);
    s->lock=NULL;
    // Losing the locker is not an unlock request.
    if(s->locked&&!s->stopping){
        wlr_seat_keyboard_clear_focus(s->seat);wlr_seat_pointer_clear_focus(s->seat);
        fprintf(stderr,"Locker disconnected: retaining black shield.\n");
    }
}
static void unlock(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,unlock);
    if(!s->lock||!s->lock->locked_sent)return;
    wlr_seat_keyboard_clear_focus(s->seat);wlr_seat_pointer_clear_focus(s->seat);
    cancel_contacts(s,NULL);s->locked=false;
    wlr_scene_node_set_enabled(&s->shield->node,false);
    wlr_scene_node_set_enabled(&s->desktop->node,true);
    wlr_scene_node_set_enabled(&s->icons->node,true);
    update_layer_focus(s);pointer_focus(s,0);
}
static void new_lock(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,new_lock);
    if(s->gesturing||s->locked||s->lock||s->seat->drag||wlr_seat_pointer_has_grab(s->seat)||
            wlr_seat_keyboard_has_grab(s->seat)||wlr_seat_touch_has_grab(s->seat)){
        wlr_session_lock_v1_destroy(data);return;
    }
    s->locked=true;s->lock=data;
    LISTEN(&s->lock->events.destroy,s,lock_destroy,lock_destroy);
    LISTEN(&s->lock->events.new_surface,s,lock_surface,lock_surface);
    LISTEN(&s->lock->events.unlock,s,unlock,unlock);
    wlr_seat_keyboard_clear_focus(s->seat);wlr_seat_pointer_clear_focus(s->seat);
    cancel_contacts(s,NULL);arrow(s);
    wlr_scene_node_set_enabled(&s->desktop->node,false);
    wlr_scene_node_set_enabled(&s->icons->node,false);
    wlr_scene_node_set_enabled(&s->shield->node,true);
    lock_layout(s);
    struct wp_output *o;wl_list_for_each(o,&s->outputs,link){
        o->protected_frame=false;o->awaiting=false;
        wlr_output_schedule_frame(o->output);
    }
}
static void presented(struct wl_listener *l,void *data){
    struct wp_output *o=wl_container_of(l,o,present);
    struct wp_server *s=o->s;
    struct wlr_output_event_present *e=data;
    if(!s->locked||!s->lock||s->lock->locked_sent||!o->awaiting||e->commit_seq!=o->lock_seq)return;
    if(!e->presented){o->awaiting=false;wlr_output_schedule_frame(o->output);return;}
    o->protected_frame=true;
    struct wp_output *p;wl_list_for_each(p,&s->outputs,link)
        if(p->output->enabled&&!p->protected_frame)return;
    wlr_session_lock_v1_send_locked(s->lock);
}
