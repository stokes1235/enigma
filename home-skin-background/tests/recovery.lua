function test_zero_blur_does_not_hide_a_normal_home_view(driver)
    gohelper={isNil=function(v) return v==nil end}
    ViewName={MainView='main',MainThumbnailView='thumbnail'} ViewType={Full=1}
    local blur=0
    ViewMgr={instance={isOpen=function() return false end,
        getOpenViewNameList=function() return {'main','normal'} end,
        getSetting=function() return {viewType=0,bgBlur=blur} end}}
    local view={viewGO={activeInHierarchy=true},_golightspine={activeInHierarchy=true},_showInScene=true}
    local state={rootVisible=true,frame=false}
    assert(driver.isVisible(view,'main',state), 'bgBlur=0 must use the native >0 policy')
    blur=4
    local visible,reason=driver.isVisible(view,'main',state)
    assert(not visible and reason=='overlay=normal')
end

function test_detached_canvas_respects_native_container_hiding(driver)
    gohelper={isNil=function(v) return v==nil end}
    ViewName={MainView='main',MainThumbnailView='thumbnail'} ViewType={Full=1}
    ViewMgr={instance={isOpen=function() return false end,getOpenViewNameList=function() return {} end}}
    local container={_isVisible=true,_canvasGroup={alpha=1}}
    local view={viewContainer=container,viewGO={activeInHierarchy=true},_golightspine={activeInHierarchy=true}}
    local state={rootVisible=true,frame=false,menuVisible=false}
    assert(driver.isVisible(view,'main',state), 'hiding ordinary menu buttons must keep the background')
    assert(driver.isVisible(view,'thumbnail',state))
    container._isVisible=false
    local visible,reason=driver.isVisible(view,'thumbnail',state)
    assert(not visible and reason=='container-hidden')
    container._isVisible=true;container._canvasGroup.alpha=0
    visible,reason=driver.isVisible(view,'thumbnail',state)
    assert(not visible and reason=='container-alpha=0')
    container._canvasGroup.alpha=1
    assert(driver.isVisible(view,'thumbnail',state))
end

function test_discovery_only_returns_completed_views_from_current_containers(driver)
    gohelper={isNil=function(v) return v==nil end}
    ViewName={MainView='main',MainThumbnailView='thumbnail'}
    MainHeroView={} MainThumbnailHeroView={}
    local container={viewGO={}}
    local view={viewGO=container.viewGO,viewContainer=container,_has_onOpen=true,
        _tryCallResultDict={onOpen=true},_golightspine={},_lightSpine={}}
    container.getMainHeroView=function() return view end
    local thumb={viewGO={}}
    local thumbView={viewGO=thumb.viewGO,viewContainer=thumb,_has_onOpen=true,
        _tryCallResultDict={onOpen=true},_golightspine={},_lightSpine={}}
    thumb._heroView=thumbView
    ViewMgr={instance={isOpen=function() return true end,
        getContainer=function(_,name) return name=='main' and container or thumb end}}
    local result=driver.discover()
    assert(#result==2 and result[1].view==view and result[2].view==thumbView)
    view._has_onOpen=false
    assert(#driver.discover()==1, 'a closed cached view must not be attached')
    view._has_onOpen=true;view._tryCallResultDict.onOpen=false
    assert(#driver.discover()==1, 'a failed onOpen must not be attached')
    view._tryCallResultDict.onOpen=true;view.viewContainer={}
    assert(#driver.discover()==1, 'a stale instance must not be attached')
    view.viewContainer=container;view.viewGO={}
    assert(#driver.discover()==1, 'a view from a different root must not be attached')
end
