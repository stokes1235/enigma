local function fixture()
    local nodes, listeners, mode, language = {}, 0, 'l2d', 'zh'
    function Vector2(x,y) return {x=x,y=y} end
    UnityEngine={}
    Color={New=function(r,g,b,a) return {r=r,g=g,b=b,a=a} end}
    TMPro={TextAlignmentOptions={Center=514}}
    GameConfig={GetCurLangShortcut=function() return language end}
    recthelper={setWidth=function(t,v) t.width=v end,setHeight=function(t,v) t.height=v end,
        setAnchorX=function(t,v) t.x=v end,setAnchorY=function(t,v) t.y=v end}
    gohelper={Type_Image='image',Type_TextMesh='text',isNil=function(v) return v==nil or v.destroyed end,
        setActive=function(node,value) assert(node.owned);node.active=value end,
        destroy=function(node) assert(node.owned);node.destroyed=true end}
    function gohelper.create2d(parent,name)
        local node={owned=true,parent=parent,name=name}
        node.transform={SetAsLastSibling=function() node.last=true end}
        nodes[#nodes+1]=node;return node
    end
    function gohelper.onceAddComponent(node,kind)
        if kind=='image' then node.image={};return node.image end
        assert(kind=='text');node.text={};return node.text
    end
    function gohelper.getClick(node)
        local listener={}
        function listener:AddClickListener(cb,owner) listeners=listeners+1;self.callback,self.owner=cb,owner end
        function listener:RemoveClickListener() listeners=listeners-1;self.callback,self.owner=nil,nil end
        node.click=listener;return listener
    end
    local nativeModel={enabled=true,activeInHierarchy=true}
    local skin={id=313403,live2dbg='313403',live2d='313403_ble'}
    local view={viewGO={},_txtanacn={font={native=true}},_heroSkinConfig=skin,_lightSpine=nativeModel}
    local api={getSource=function() return mode end,setSource=function(v) mode=v end,
        backgroundFor=function(s) return mode,s and (mode=='illustration' and tostring(s.id) or s.live2dbg) end}
    return {view=view,api=api,nodes=nodes,model=nativeModel,skin=skin,
        count=function() return listeners end,mode=function() return mode end,
        language=function(value) language=value end}
end

function test_home_button_changes_only_the_background_source(controls)
    local f=fixture();controls.update(f.view,f.api,true)
    local button=f.nodes[1]
    assert(button.name=='homeBackgroundSourceButton' and button.active and button.image.raycastTarget)
    assert(f.nodes[2].text.text=='背景：L2D' and not f.nodes[2].text.raycastTarget)
    button.click.callback(button.click.owner);controls.update(f.view,f.api,true)
    assert(f.mode()=='illustration' and f.nodes[2].text.text=='背景：立绘')
    assert(f.view._lightSpine==f.model and f.model.enabled and f.model.activeInHierarchy)
    button.click.callback(button.click.owner);assert(f.mode()=='l2d')
    controls.dispose(f.view);assert(f.count()==0)
end

function test_home_button_is_single_owned_control_and_reuses_native_font(controls)
    local f=fixture()
    for _=1,50 do controls.update(f.view,f.api,true) end
    assert(#f.nodes==2 and f.count()==1)
    assert(f.nodes[2].text.font==f.view._txtanacn.font)
    assert(f.nodes[1].transform.x==-34 and f.nodes[1].transform.y==-108 and f.nodes[1].last)
    controls.dispose(f.view);assert(f.nodes[1].destroyed and f.count()==0 and not f.view.viewGO.destroyed)
    controls.dispose(f.view);assert(f.count()==0)
end

function test_home_button_hides_with_the_home_menu_and_can_resume(controls)
    local f=fixture();controls.update(f.view,f.api,false);assert(#f.nodes==0)
    controls.update(f.view,f.api,true);controls.update(f.view,f.api,false)
    assert(not f.nodes[1].active and f.count()==1)
    controls.update(f.view,f.api,true);assert(f.nodes[1].active and #f.nodes==2 and f.count()==1)
    controls.dispose(f.view)
end

function test_home_button_language_and_missing_background_are_explained(controls)
    local f=fixture();f.skin.live2dbg=nil
    controls.update(f.view,f.api,true);assert(f.nodes[2].text.text=='背景：L2D（暂无）')
    f.language('tw');controls.update(f.view,f.api,true);assert(f.nodes[2].text.text=='背景：L2D（暫無）')
    f.language('jp');controls.update(f.view,f.api,true);assert(string.find(f.nodes[2].text.text,'BG: L2D',1,true))
    controls.dispose(f.view)
end

function test_home_button_waits_for_native_font_without_partial_nodes(controls)
    local f=fixture();f.view._txtanacn.font=nil
    controls.update(f.view,f.api,true);assert(#f.nodes==0 and f.count()==0)
    f.view._txtanacn.font={native=true};controls.update(f.view,f.api,true)
    assert(#f.nodes==2 and f.count()==1);controls.dispose(f.view)
end

function test_home_buttons_do_not_share_listeners_between_views(controls)
    local f=fixture();local other={viewGO={},_txtanacn=f.view._txtanacn,_heroSkinConfig=f.skin}
    controls.update(f.view,f.api,true);controls.update(other,f.api,true)
    assert(f.count()==2)
    controls.dispose(f.view);assert(f.count()==1 and not f.nodes[3].destroyed)
    controls.dispose(other);assert(f.count()==0)
end
