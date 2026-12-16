// Touch points use seat IDs, not device-local slot numbers. Keep the
// surface-local offset from the original down even when leaving the surface.
static int slot(struct wp_server *s,struct wlr_touch *touch,int id,bool allocate){
    int free_slot=-1;
    for(int i=0;i<32;i++){
        if(s->contacts[i].device==touch && s->contacts[i].id==id)return i;
        if(!s->contacts[i].device)free_slot=i;
    }
    return allocate?free_slot:-1;
}
static void touch_down(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,touch_down);struct wlr_touch_down_event *e=data;
    int i=slot(s,e->touch,e->touch_id,true);if(i<0)return;
    double x,y,sx,sy;
    wlr_cursor_absolute_to_layout_coords(s->cursor,&e->touch->base,e->x,e->y,&x,&y);
    struct wlr_surface *surf=NULL;struct wp_view *v=hit_at(s,x,y,&surf,&sx,&sy);
    if(!surf)return;
    if(v&&v->mapped)policy_activate(s->policy,v);
    if(wlr_seat_touch_notify_down(s->seat,surf,e->time_msec,i,sx,sy))
        s->contacts[i]=(struct contact){e->touch,e->touch_id,x-sx,y-sy};
}
static void touch_motion(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,touch_motion);struct wlr_touch_motion_event *e=data;
    int i=slot(s,e->touch,e->touch_id,false);if(i<0)return;
    double x,y;wlr_cursor_absolute_to_layout_coords(s->cursor,&e->touch->base,e->x,e->y,&x,&y);
    double sx=x-s->contacts[i].dx,sy=y-s->contacts[i].dy;
    if(s->seat->drag){
        struct wlr_surface *surf=NULL;hit_at(s,x,y,&surf,&sx,&sy);
        if(surf)wlr_seat_touch_point_focus(s->seat,surf,e->time_msec,i,sx,sy);
        else wlr_seat_touch_point_clear_focus(s->seat,e->time_msec,i);
        wlr_scene_node_set_position(&s->icons->node,x,y);
    }
    wlr_seat_touch_notify_motion(s->seat,e->time_msec,i,sx,sy);
}
static void touch_up(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,touch_up);struct wlr_touch_up_event *e=data;
    int i=slot(s,e->touch,e->touch_id,false);if(i<0)return;
    wlr_seat_touch_notify_up(s->seat,e->time_msec,i);s->contacts[i].device=NULL;
}
static void cancel_contacts(struct wp_server *s,struct wlr_touch *dev){
    for(int i=0;i<32;i++)if(s->contacts[i].device&&(!dev||s->contacts[i].device==dev)){
        struct wlr_touch_point *p=wlr_seat_touch_get_point(s->seat,i);
        if(p&&p->client)wlr_seat_touch_notify_cancel(s->seat,p->client);
        s->contacts[i].device=NULL;
    }
}
static void touch_cancel(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,touch_cancel);struct wlr_touch_cancel_event *e=data;
    cancel_contacts(s,e->touch);
}
static void touch_frame(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,touch_frame);wlr_seat_touch_notify_frame(s->seat);
}
static struct wlr_tablet_v2_tablet_tool *tool_at(struct wp_server *s,struct wlr_tablet *tablet,struct wlr_tablet_tool *tool,double x,double y){
    if(!tablet->base.data)return NULL;
    if(!tool->data)tool->data=wlr_tablet_tool_create(s->tablets,s->seat,tool);
    struct wlr_tablet_v2_tablet_tool *t=tool->data;if(!t)return NULL;
    wlr_cursor_warp_absolute(s->cursor,&tablet->base,x,y);
    struct wlr_surface *surf;double sx,sy;hit(s,&surf,&sx,&sy);
    if(surf&&wlr_surface_accepts_tablet_v2(tablet->base.data,surf)){
        if(t->focused_surface!=surf)wlr_tablet_v2_tablet_tool_notify_proximity_in(t,tablet->base.data,surf);
        wlr_tablet_v2_tablet_tool_notify_motion(t,sx,sy);return t;
    }
    if(t->focused_surface)wlr_tablet_v2_tablet_tool_notify_proximity_out(t);
    return NULL;
}
static void tool_axis(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,tool_axis);struct wlr_tablet_tool_axis_event *e=data;
    struct wlr_tablet_v2_tablet_tool *t=tool_at(s,e->tablet,e->tool,
        e->updated_axes&WLR_TABLET_TOOL_AXIS_X?e->x:NAN,e->updated_axes&WLR_TABLET_TOOL_AXIS_Y?e->y:NAN);
    if(!t){motion_common(s,e->time_msec);return;}
    if(e->updated_axes&WLR_TABLET_TOOL_AXIS_PRESSURE)wlr_tablet_v2_tablet_tool_notify_pressure(t,e->pressure);
    if(e->updated_axes&(WLR_TABLET_TOOL_AXIS_TILT_X|WLR_TABLET_TOOL_AXIS_TILT_Y))wlr_tablet_v2_tablet_tool_notify_tilt(t,e->tilt_x,e->tilt_y);
}
static void tool_proximity(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,tool_proximity);struct wlr_tablet_tool_proximity_event *e=data;
    if(e->state==WLR_TABLET_TOOL_PROXIMITY_IN)tool_at(s,e->tablet,e->tool,e->x,e->y);
    else if(e->tool->data)wlr_tablet_v2_tablet_tool_notify_proximity_out(e->tool->data);
}
static void tool_tip(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,tool_tip);struct wlr_tablet_tool_tip_event *e=data;
    bool down=e->state==WLR_TABLET_TOOL_TIP_DOWN;
    struct wlr_tablet_v2_tablet_tool *t=tool_at(s,e->tablet,e->tool,e->x,e->y);
    if(!down&&s->pen_click){wlr_seat_pointer_notify_button(s->seat,e->time_msec,BTN_LEFT,WL_POINTER_BUTTON_STATE_RELEASED);s->pen_click=false;wlr_seat_pointer_notify_frame(s->seat);return;}
    if(down){struct wlr_surface *surf;double sx,sy;struct wp_view *v=hit(s,&surf,&sx,&sy);
        if(v&&v->mapped)policy_activate(s->policy,v);}
    if(t){
        if(down)wlr_tablet_v2_tablet_tool_notify_down(t);
        else wlr_tablet_v2_tablet_tool_notify_up(t);
    }else if(down){
        pointer_focus(s,e->time_msec);s->pen_click=true;
        wlr_seat_pointer_notify_button(s->seat,e->time_msec,BTN_LEFT,WL_POINTER_BUTTON_STATE_PRESSED);
        wlr_seat_pointer_notify_frame(s->seat);
    }
}
static void on_drag(struct wl_listener *l,void *data){
    struct wp_server *s=wl_container_of(l,s,on_drag);struct wlr_drag *d=data;
    if(d->icon){
        wlr_scene_node_set_position(&s->icons->node,s->cursor->x,s->cursor->y);
        wlr_scene_drag_icon_create(s->icons,d->icon);
    }
}
static void attach_extra(struct wp_server *s){
    LISTEN(&s->seat->events.start_drag,s,on_drag,on_drag);
#define EXTRA(name,callback) LISTEN(&s->cursor->events.name,s,callback,callback)
    EXTRA(touch_down,touch_down);EXTRA(touch_up,touch_up);EXTRA(touch_motion,touch_motion);
    EXTRA(touch_cancel,touch_cancel);EXTRA(touch_frame,touch_frame);
    EXTRA(tablet_tool_axis,tool_axis);EXTRA(tablet_tool_tip,tool_tip);EXTRA(tablet_tool_proximity,tool_proximity);
#undef EXTRA
}
