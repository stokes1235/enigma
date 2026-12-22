local function check(value, message) assert(value, message or "check failed") end

local function fixture()
    local requests, timers, values = {}, {}, {}
    local driver = {}
    local api = Controller.create(driver, {
        get = function(key, fallback) return values[key] == nil and fallback or values[key] end,
        set = function(key, value) values[key] = value end,
        save = function() end,
    })
    function driver.getSkin(view) return view.skin end
    function driver.createRequest(view)
        if view.failCreate then error("unavailable image component") end
        local request = { view = view, visible = false }
        requests[#requests + 1] = request
        return request
    end
    function driver.load(request, path, callback) request.path, request.callback = path, callback end
    function driver.isLoaded(request) return request.loaded == true end
    function driver.fit(request, view)
        request.fits = (request.fits or 0) + 1
        if view.failFit then error("unavailable rendering API") end
        return view.ready
    end
    function driver.setVisible(request, visible) request.visible = visible end
    function driver.dispose(request)
        request.visible, request.disposed = false, (request.disposed or 0) + 1
    end
    function driver.resetRendering(request) request.reset = true end
    function driver.watch(callback, state) timers[state] = callback end
    function driver.unwatch(_, state) timers[state] = nil end
    function driver.isVisible(view, _, state)
        return view.visible and state.rootVisible and not state.frame
    end
    local cls = {}
    function cls:onOpen() self.openCalls = (self.openCalls or 0) + 1; return "open", nil, 7 end
    function cls:_updateHero() return "hero", nil, 9 end
    function cls:_onLightSpineLoaded() end
    function cls:_onScreenResize() end
    function cls:_setViewVisible() end
    function cls:_setViewRootVisible() end
    function cls:showInFrame() self._showInScene = false end
    function cls:showInScene() self._showInScene = true end
    function cls:onClose() self.closeCalls = (self.closeCalls or 0) + 1 end
    function cls:onDestroyView() end
    function cls:_onBeginLogout() end
    function cls:_onSceneClose() end
    api.install(cls, "main")
    local view = setmetatable({ visible = true, ready = true,
        skin = { id = 313403, live2d = "313403_ble", live2dbg = "313403" } }, { __index = cls })
    return {
        api = api, cls = cls, view = view, requests = requests, values = values, driver = driver,
        tick = function() for _, callback in pairs(timers) do callback() end end,
        timerCount = function() local n=0; for _ in pairs(timers) do n=n+1 end; return n end,
        finish = function(request, ok) request.loaded = ok ~= false; request.callback() end,
    }
end

function test_source_switch_caches_both_sources_and_keeps_the_character()
    local f=fixture();f.api.setEnabled(true);f.view:onOpen()
    local first=f.requests[1]
    check(first.source=='l2d' and first.dimAlpha==0.65)
    check(f.api.setSource('illustration'))
    local second=f.requests[2]
    check(not first.disposed and not first.visible and second.source=='illustration' and second.path=='313403')
    f.finish(first);f.tick();check(not second.visible)
    f.finish(second);f.tick();check(second.visible)
    check(f.view.skin.live2d=='313403_ble' and f.view.visible and f.view.openCalls==1)
    f.api.setSource('l2d');check(not second.disposed and not second.visible and #f.requests==2)
    check(first.visible, 'a cached source must switch immediately without another click or tick')
end

function test_source_preference_is_saved_even_while_background_is_off()
    local f=fixture();check(not f.api.isEnabled() and f.api.getSource()=='l2d')
    f.api.setSource('illustration');check(f.values.CodexHomeSkinBackgroundSourceV1==0 and #f.requests==0)
    f.view.skin={id=313401,live2d='313401_ble',live2dbg=''}
    f.api.setEnabled(true);f.view:onOpen()
    check(f.requests[1].source=='illustration' and f.requests[1].path=='313401')
    f.api.setSource('l2d')
    check(#f.requests==1 and not f.requests[1].visible and f.api.describe().views[1].identity==nil)
    f.api.setSource('illustration');check(#f.requests==1 and not f.requests[1].disposed)
    f.api.setSource('l2d')
    check(not f.api.setSource('unknown') and f.api.getSource()=='l2d')
end

function test_scene_brightness_updates_without_reloading_or_dimming_the_artwork()
    local f=fixture();f.api.setEnabled(true);f.view:onOpen();f.finish(f.requests[1]);f.tick()
    local request=f.requests[1]
    for _,value in ipairs({2,3,0,1}) do
        check(f.api.setBrightness(value));f.tick()
        check(#f.requests==1 and request.visible and not request.disposed)
        check(request.dimAlpha==({[0]=0,[1]=0.65,[2]=0.82,[3]=1})[value])
    end
    check(not f.api.setBrightness(7) and f.api.getBrightness()==1)
    check(f.view.skin.live2d=='313403_ble' and f.view.visible)
end

function test_invalid_stored_source_and_brightness_use_safe_defaults()
    local f=fixture()
    f.values.CodexHomeSkinBackgroundSourceV1=91
    f.values.CodexHomeSceneBrightnessV1=-1
    check(f.api.getSource()=='l2d' and f.api.getBrightness()==1 and f.api.getDimAlpha()==0.65)
end

function test_skin_image_brightness_is_saved_independently_and_applied_without_a_click()
    local f=fixture();check(f.api.getSkinBrightness()==100)
    f.api.setEnabled(true);f.view:onOpen();f.finish(f.requests[1])
    local request=f.requests[1]
    for _,value in ipairs({50,75,100,125,150,175,200,100}) do
        check(f.api.setSkinBrightness(value))
        check(request.visible and request.skinBrightness==value and #f.requests==1)
        check(request.dimAlpha==0.65 and f.api.getBrightness()==1)
        check(f.values.CodexHomeSkinImageBrightnessV1==value)
    end
    check(f.api.describe().skinBrightness==100 and f.view.visible)
    for _,value in ipairs({0,25,101,201,'150',false}) do check(not f.api.setSkinBrightness(value)) end
    f.values.CodexHomeSkinImageBrightnessV1=999
    check(f.api.getSkinBrightness()==100)
end

function test_skin_image_brightness_before_loading_and_after_source_switch_uses_the_latest_value()
    local f=fixture();f.driver.prefetch=f.driver.load
    f.api.setSkinBrightness(150);f.api.setEnabled(true);f.view:onOpen()
    local dynamic=f.requests[1];check(dynamic.skinBrightness==150 and not dynamic.visible)
    f.api.setSkinBrightness(175);f.finish(dynamic)
    check(dynamic.visible and dynamic.skinBrightness==175 and #f.requests==2)
    local art=f.requests[2];f.finish(art)
    f.api.setSource('illustration')
    check(art.visible and art.skinBrightness==175 and not dynamic.visible and #f.requests==2)
    f.api.setSkinBrightness(125);f.api.setSource('l2d')
    check(dynamic.visible and dynamic.skinBrightness==125 and #f.requests==2)
    f.view:onClose();check(dynamic.disposed==1 and art.disposed==1)
end

function test_skin_image_brightness_persists_while_disabled_and_survives_reattachment()
    local f=fixture();f.api.setSkinBrightness(200)
    check(#f.requests==0 and not f.api.isEnabled())
    f.api.setEnabled(true);f.view:onOpen();f.finish(f.requests[1])
    check(f.requests[1].skinBrightness==200 and f.requests[1].visible)
    f.view:onClose();f.view:onOpen();f.finish(f.requests[2])
    check(f.requests[2].skinBrightness==200 and f.requests[2].visible)
    f.api.setBrightness(3)
    check(f.requests[2].skinBrightness==200 and f.requests[2].dimAlpha==1)
end

function test_background_button_failure_does_not_stop_the_background_or_repeat_each_frame()
    local f=fixture();local calls,disposed=0,0
    f.driver.updateControls=function() calls=calls+1;error('button unavailable') end
    f.driver.disposeControls=function() disposed=disposed+1 end
    f.api.setEnabled(true);f.view:onOpen();f.finish(f.requests[1]);f.tick()
    check(f.requests[1].visible and calls==1 and disposed==1)
    for _=1,10 do f.tick() end
    check(calls==1)
    f.view:onClose();check(disposed==2 and f.view.closeCalls==1)
end

function test_late_attached_button_follows_the_existing_native_menu_flag()
    local f=fixture();local seen
    f.driver.updateControls=function(_,_,_,state) seen=state.menuVisible end
    f.view._mainViewVisible=false
    f.api.setEnabled(true);f.api.attach(f.view,'main')
    f.finish(f.requests[1]);f.tick()
    check(seen==false and f.requests[1].visible)
    f.view._mainViewVisible=true;f.tick()
    check(seen==true and f.requests[1].visible and #f.requests==1)
end

function test_late_discovery_attaches_an_existing_home_without_replaying_on_open()
    local f=fixture()
    local found={}
    f.driver.discover=function() return found end
    f.api.setEnabled(true)
    check(#f.requests==0 and f.timerCount()==1)
    found={{view=f.view,kind='main'}}
    for _=1,30 do f.tick() end
    check(#f.requests==1 and f.view.openCalls==nil and f.timerCount()==2)
    f.api.reconcile();f.api.reconcile()
    check(#f.requests==1 and f.timerCount()==2)
    f.finish(f.requests[1]);f.tick()
    check(f.requests[1].visible)
    f.api.setEnabled(false)
    check(f.timerCount()==1 and f.requests[1].disposed==1)
    f.view:onClose();check(f.timerCount()==0)
end

function test_loaded_texture_is_detected_even_without_a_loader_callback()
    local f=fixture();f.api.setEnabled(true);f.view:onOpen()
    f.requests[1].loaded=true
    f.tick()
    check(f.requests[1].visible and f.api.describe().views[1].loaded)
end

function test_native_close_flag_cleans_up_a_late_attached_view()
    local f=fixture()
    f.driver.isOpen=function(view) return view._has_onOpen end
    f.view._has_onOpen=true
    f.api.setEnabled(true);f.api.attach(f.view,'main')
    f.finish(f.requests[1]);f.tick();check(f.requests[1].visible)
    f.view._has_onOpen=false;f.tick()
    check(f.requests[1].disposed==1 and f.timerCount()==0 and #f.api.describe().views==0)
end

function test_model_load_retries_a_failed_image_for_the_same_skin()
    local f=fixture();f.api.setEnabled(true);f.view:onOpen()
    f.finish(f.requests[1],false)
    f.view:_onLightSpineLoaded()
    check(#f.requests==2 and f.requests[1].disposed==1)
    f.finish(f.requests[2]);f.tick()
    check(f.requests[2].visible and f.api.describe().views[1].error==nil)
end

function test_status_diagnostics_are_logged_only_when_the_state_changes()
    local f=fixture();local logs={}
    f.driver.log=function(text) logs[#logs+1]=text end
    f.api.setEnabled(true);f.view:onOpen();f.finish(f.requests[1]);f.tick()
    local count=#logs
    for _=1,20 do f.tick() end
    check(#logs==count, 'steady frames must not flood the launcher log')
    check(string.find(logs[count],'visible',1,true))
    f.view.visible=false;f.tick()
    check(#logs==count+1 and string.find(logs[#logs],'hidden',1,true))
end

function test_image_timeout_reports_once_and_allows_late_completion()
    local f=fixture();local time,logs=0,{}
    f.driver.now=function() return time end
    f.driver.log=function(text) logs[#logs+1]=text end
    f.api.setEnabled(true);f.view:onOpen()
    time=31;f.tick()
    check(string.find(logs[#logs],'waiting-image',1,true))
    local count=#logs;time=40;f.tick();check(#logs==count)
    f.requests[1].loaded=true;f.tick()
    check(f.requests[1].visible and string.find(logs[#logs],'visible',1,true))
end

function test_default_off_and_live_toggle()
    local f = fixture()
    f.view:onOpen(); check(#f.requests == 0)
    f.api.setEnabled(true); check(#f.requests == 1 and not f.requests[1].visible)
    f.finish(f.requests[1]); f.tick(); check(f.requests[1].visible)
    f.api.setEnabled(false)
    check(f.requests[1].disposed == 1 and not f.requests[1].visible)
    f.tick(); check(#f.requests == 1)
end

function test_asynchronous_skin_switch_never_restores_an_old_image()
    local f = fixture(); f.api.setEnabled(true); f.view:onOpen()
    local old = f.requests[1]
    f.view.skin = { id = 315803, live2d = "315803", live2dbg = "315803" }
    f.view:_updateHero(); local current = f.requests[2]
    f.finish(current); f.tick(); check(current.visible)
    f.finish(old); f.tick()
    check(old.disposed == 1 and not old.visible and current.visible)
    check(f.api.describe().views[1].identity == "315803:315803")
end

function test_rapid_close_during_load_releases_and_cancels_the_watcher()
    local f = fixture(); f.api.setEnabled(true); f.view:onOpen()
    local pending = f.requests[1]
    f.view:onClose(); f.finish(pending); f.tick()
    check(pending.disposed == 1 and not pending.visible and f.timerCount() == 0)
    f.view:onDestroyView(); check(pending.disposed == 1)
end

function test_missing_background_restores_the_native_scene()
    for _, skin in ipairs({ {id=1,live2d="a",live2dbg=""}, {id=2,live2d="",live2dbg=""} }) do
        local f=fixture(); f.api.setEnabled(true); f.view:onOpen(); local old=f.requests[1]
        f.view.skin=skin; f.view:_updateHero(); f.finish(old); f.tick()
        check(#f.requests==1 and old.disposed==1 and not old.visible)
    end
end

function test_configured_background_is_independent_of_the_foreground_model_type()
    local f=fixture();f.api.setEnabled(true)
    f.view.skin={id=2,live2d='',live2dbg='spine-bg'};f.view:onOpen()
    check(#f.requests==1 and f.requests[1].path=='spine-bg')
    f.finish(f.requests[1])
    check(f.requests[1].visible)
end

function test_image_completion_applies_source_and_brightness_without_a_click_or_tick()
    local f=fixture();f.api.setEnabled(true);f.view:onOpen()
    f.api.setSource('illustration');f.api.setBrightness(3)
    f.finish(f.requests[2])
    check(f.requests[2].visible and f.requests[2].dimAlpha==1)
    check(f.api.describe().views[1].visible and not f.requests[1].visible)
end

function test_synchronous_image_completion_does_not_recurse_or_wait_for_late_update()
    local f=fixture();local calls=0
    f.driver.load=function(request,path,callback)
        calls=calls+1;check(calls<3,'recursive image loading')
        request.path,request.loaded=path,true;callback()
    end
    f.api.setEnabled(true);f.view:onOpen()
    check(#f.requests==1 and f.requests[1].visible and calls==1)
end

function test_other_source_is_prefetched_and_only_two_requests_survive_per_skin()
    local f=fixture();f.driver.prefetch=f.driver.load
    f.api.setEnabled(true);f.view:onOpen();f.finish(f.requests[1])
    check(#f.requests==2 and f.requests[2].source=='illustration' and not f.requests[2].visible)
    f.finish(f.requests[2]);check(not f.requests[2].visible and f.requests[1].visible)
    for _=1,5 do
        f.api.setSource('illustration');check(f.requests[2].visible and not f.requests[1].visible)
        f.api.setSource('l2d');check(f.requests[1].visible and not f.requests[2].visible)
    end
    check(#f.requests==2)
    f.view.skin={id=306604,live2d='306604_37',live2dbg='306604'};f.view:_updateHero()
    check(#f.requests==3 and f.requests[1].disposed==1 and f.requests[2].disposed==1)
    f.finish(f.requests[3]);check(#f.requests==4)
    f.api.setEnabled(false)
    check(f.requests[3].disposed==1 and f.requests[4].disposed==1)
    f.finish(f.requests[4]);check(not f.requests[4].visible and #f.requests==4)
end

function test_settings_changes_discover_an_existing_view_immediately()
    local f=fixture();local found={}
    f.driver.discover=function() return found end
    f.api.setEnabled(true);found={{view=f.view,kind='main'}}
    f.api.setSource('illustration')
    check(#f.requests==1 and f.requests[1].source=='illustration')
    f.finish(f.requests[1]);check(f.requests[1].visible)
    f.api.setBrightness(3);check(f.requests[1].dimAlpha==1 and f.requests[1].visible)
end

function test_repeated_refresh_does_not_reload_the_same_skin()
    local f=fixture(); f.api.setEnabled(true); f.view:onOpen(); f.finish(f.requests[1])
    for _=1,5 do f.view:_updateHero(); f.view:_onScreenResize(); f.tick() end
    check(#f.requests==1 and f.requests[1].visible)
end

function test_frame_and_menu_visibility_do_not_discard_the_current_image()
    local f=fixture(); f.api.setEnabled(true); f.view:onOpen(); f.finish(f.requests[1]); f.tick()
    f.view:showInFrame(); check(not f.requests[1].visible)
    f.view:showInScene(); check(f.requests[1].visible)
    f.view:_setViewVisible(false); check(f.requests[1].visible, "hiding menu must keep the character background")
    f.view:_setViewVisible(true); check(f.requests[1].visible)
    f.view:_setViewRootVisible(false); check(not f.requests[1].visible)
    f.view:_setViewRootVisible(true); check(f.requests[1].visible and #f.requests==1)
end

function test_rendering_api_failure_is_hidden_and_can_be_retried_after_model_load()
    local f=fixture(); f.api.setEnabled(true); f.view:onOpen(); f.finish(f.requests[1])
    f.view.failFit=true; f.tick(); check(not f.requests[1].visible and f.requests[1].reset)
    local attempts=f.requests[1].fits; f.tick(); check(f.requests[1].fits==attempts)
    f.view.failFit=false; f.view:_onLightSpineLoaded(); check(f.requests[1].visible)
end

function test_image_load_failure_keeps_the_original_view_usable()
    local f=fixture(); f.api.setEnabled(true); f.view:onOpen(); f.finish(f.requests[1],false); f.tick()
    check(not f.requests[1].visible and f.api.describe().views[1].error)
    local a,b,c=f.view:_updateHero(); check(a=="hero" and b==nil and c==9)
    f.view:onClose(); check(f.view.closeCalls==1)
end

function test_original_return_values_and_idempotent_install_are_preserved()
    local f=fixture(); f.api.install(f.cls,"main"); f.api.setEnabled(true)
    local a,b,c=f.view:onOpen()
    check(a=="open" and b==nil and c==7 and f.view.openCalls==1)
    check(#f.requests==1 and f.timerCount()==1)
end

function test_multiple_view_instances_have_independent_image_requests()
    local f=fixture(); f.api.setEnabled(true); f.view:onOpen()
    local second=setmetatable({visible=true,ready=true,skin=f.view.skin},{__index=f.cls})
    second:onOpen(); check(#f.requests==2 and f.timerCount()==2)
    f.finish(f.requests[1]); f.finish(f.requests[2]); f.tick()
    f.view.visible=false; f.tick()
    check(not f.requests[1].visible and f.requests[2].visible)
    f.view:onClose(); check(f.requests[1].disposed==1 and not f.requests[2].disposed)
    second:onClose(); check(f.timerCount()==0)
end

function test_scene_close_and_logout_are_terminal_for_pending_callbacks()
    for _, method in ipairs({"_onSceneClose","_onBeginLogout"}) do
        local f=fixture(); f.api.setEnabled(true); f.view:onOpen(); local pending=f.requests[1]
        f.view[method](f.view); f.finish(pending); f.tick()
        check(not pending.visible and pending.disposed==1 and f.timerCount()==0)
    end
end

function test_discovery_cannot_reattach_a_terminated_view_before_a_new_on_open()
    for _,method in ipairs({'_onSceneClose','_onBeginLogout'}) do
        local f=fixture()
        f.driver.discover=function() return {{view=f.view,kind='main'}} end
        f.api.setEnabled(true)
        check(#f.requests==1 and f.timerCount()==2)
        f.finish(f.requests[1]);f.tick();check(f.requests[1].visible)
        f.view[method](f.view)
        for _=1,60 do f.tick() end
        f.api.reconcile()
        check(#f.requests==1 and f.requests[1].disposed==1 and #f.api.describe().views==0)
        f.view:onOpen()
        check(#f.requests==2 and f.timerCount()==2)
        f.finish(f.requests[2]);f.tick();check(f.requests[2].visible)
    end
end

function test_reopen_creates_a_fresh_owner_after_closing()
    local f=fixture(); f.api.setEnabled(true); f.view:onOpen(); local first=f.requests[1]
    f.view:onClose(); f.view:onOpen(); local second=f.requests[2]
    f.finish(first); f.finish(second); f.tick()
    check(first.disposed==1 and not first.visible and second.visible and f.timerCount()==1)
end

function test_fullscreen_overlay_and_hidden_character_are_hidden_on_tick()
    local f=fixture(); f.api.setEnabled(true); f.view:onOpen(); f.finish(f.requests[1]); f.tick()
    f.view.visible=false; f.tick(); check(not f.requests[1].visible)
    f.view.visible=true; f.view.ready=false; f.tick(); check(not f.requests[1].visible)
    f.view.ready=true; f.tick(); check(f.requests[1].visible)
end

function test_persistent_creation_failure_does_not_allocate_again_each_frame()
    local f=fixture(); f.api.setEnabled(true); f.view.failCreate=true; f.view:onOpen()
    check(f.api.describe().views[1].error)
    for _=1,10 do f.tick() end
    check(#f.requests==0)
    f.view.failCreate=false
    for _=1,10 do f.tick() end
    check(#f.requests==0, "only a model/skin change or explicit toggle should retry")
    f.view:_onLightSpineLoaded(); check(#f.requests==1)
    f.finish(f.requests[1]); f.tick(); check(f.requests[1].visible)
end

function test_model_change_retries_a_failed_image_request()
    local f=fixture(); f.api.setEnabled(true); f.view:onOpen(); f.finish(f.requests[1],false)
    f.view.skin={id=2,live2d="new",live2dbg="new"}; f.tick()
    check(#f.requests==2)
    f.finish(f.requests[2]); f.tick(); check(f.requests[2].visible)
end
