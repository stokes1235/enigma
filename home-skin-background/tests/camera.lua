local function fixture(driver)
    function typeof(value) return value end
    function Vector2(x,y) return {x=x,y=y} end
    function Vector3(x,y,z) return {x=x,y=y,z=z} end
    -- Match the APIs used in native game Lua. Deliberately omit CreatePrimitive,
    -- Material.Instantiate and any mesh/UI-material compatibility assumptions.
    local worldSpace={name='WorldSpace'}
    local layerValues={[0]=0,[8]=100,[-900]=200,[7100]=-100}
    UnityEngine={Renderer="renderer",Canvas="canvas",RenderMode={WorldSpace=worldSpace},
        SortingLayer={GetLayerValueFromID=function(id) return assert(layerValues[id],'unknown layer') end}}
    Color={New=function(r,g,b,a) return {r=r,g=g,b=b,a=a} end}
    local materials,destroyedMaterials={},{}
    local function makeMaterial(color)
        local material={color=Color.New(color.r,color.g,color.b,color.a),writes=0}
        function material:HasProperty(key) return key=='_Color' end
        function material:GetColor(key) assert(key=='_Color');return self.color end
        function material:SetColor(key,value)
            assert(key=='_Color');self.color=value;self.writes=self.writes+1
        end
        return material
    end
    local defaultMaterial=makeMaterial(Color.New(1,1,1,1))
    UnityEngine.Material={Instantiate=function(original)
        assert(original==defaultMaterial,'only the owned Image UI material may be cloned')
        local material=makeMaterial(original.color);materials[#materials+1]=material;return material
    end}
    UnityEngine.Object={Destroy=function(material)
        assert(material~=defaultMaterial,'shared UI material cannot be destroyed')
        material.destroyed=true;destroyedMaterials[#destroyedMaterials+1]=material
    end}
    local nodes,parents,scans,projections={},0,0,0
    gohelper={Type_Image="image",isNil=function(value) return value==nil or value.destroyed end,
        destroy=function(value) value.destroyed=true end}
    function gohelper.create2d(parent,name)
        local node={name=name}
        node.transform={parent=parent,SetParent=function(t,p)
            parents=parents+1;t.parent=p
        end,SetAsFirstSibling=function() node.firstSibling=true end}
        nodes[#nodes+1]=node
        return node
    end
    function gohelper.onceAddComponent(node,kind)
        if kind=="image" then
            local values={material=defaultMaterial,color=Color.New(1,1,1,1)}
            -- Image vertex tint is Color32 and clamps RGB at 1. A brightness
            -- implementation that only writes image.color cannot brighten.
            node.image=setmetatable({}, {__index=values,__newindex=function(_,key,value)
                if key=='color' then value=Color.New(math.min(1,value.r),math.min(1,value.g),math.min(1,value.b),value.a) end
                values[key]=value
            end});return node.image
        end
        assert(kind=="canvas")
        local properties={}
        node.canvas=setmetatable({}, {__index=properties,__newindex=function(_,key,value)
            if key=='renderMode' then
                assert(value==worldSpace,'UnityEngine.RenderMode expected, got '..type(value))
                if node.failModeOnce then node.failModeOnce=false;error('temporary canvas setter failure') end
            end
            properties[key]=value
        end})
        return node.canvas
    end
    function gohelper.getSingleImage(node)
        local loader={}
        function loader:LoadImage(path,cb) self.path,self.callback=path,cb end
        function loader:UnLoadImage() self.unloaded=true end
        node.loader=loader;return loader
    end
    recthelper={setWidth=function(t,n) t.width=n end,setHeight=function(t,n) t.height=n end}
    transformhelper={setLocalPos=function(t,x,y,z) t.position={x,y,z} end,
        setLocalRotation=function(t,x,y,z) t.rotation={x,y,z} end,
        setLocalScale=function(t,x,y,z) t.scale={x,y,z} end}
    ResUrl={getCharacterSkinLive2dBg=function(bg) return "singlebg/characterskin/live2dbg/"..bg..".png" end,
        getHeadIconImg=function(bg) return 'singlebg/headicon_img/'..bg..'.png' end}
    local nativeMaterial={renderQueue=2000}
    local renderer={enabled=true,gameObject={activeInHierarchy=true},sortingLayerID=0,sortingOrder=5,
        bounds={center=Vector3(0,0,5),extents=Vector3(1,1,1)}}
    -- The adapter needs bounds and sorting, not an allocation of sharedMaterials.
    setmetatable(renderer,{__index=function(_,key)
        if key=='sharedMaterials' then error('native materials must not be queried or changed') end
    end})
    local model={activeInHierarchy=true,layer=11}
    local renderers={Length=1,[0]=renderer}
    function model:GetComponentsInChildren() scans=scans+1;return renderers end
    local camera={enabled=true,cullingMask=2048,gameObject={activeInHierarchy=true},nearClipPlane=0.1,farClipPlane=100,width=16}
    camera.transform={forward=Vector3(0,0,1),InverseTransformPoint=function(_,value) return value end}
    function camera:ViewportToWorldPoint(value)
        projections=projections+1
        return Vector3((value.x-0.5)*self.width,(value.y-0.5)*9,value.z)
    end
    CameraMgr={instance={getUnitCamera=function() return camera end,getMainCamera=function() return nil end}}
    local view={viewGO={},_lightSpine={getSpineGo=function() return model end,
        getRenderer=function() return renderer end}}
    local request=driver.createRequest(view)
    local sprite={rect={width=1600,height=900},texture={width=1600,height=900}}
    return {request=request,view=view,model=model,camera=camera,renderer=renderer,nodes=nodes,
        renderers=renderers,material=nativeMaterial,sprite=sprite,
        ready=function() request.image.sprite=sprite end,
        parents=function() return parents end,scans=function() return scans end,
        projections=function() return projections end,materials=materials,destroyedMaterials=destroyedMaterials,
        defaultMaterial=defaultMaterial}
end

function test_skin_brightness_boosts_rgb_in_an_owned_material_without_changing_alpha(driver)
    local f=fixture(driver);f.ready();f.request.skinBrightness=150;f.request.dimAlpha=1
    assert(driver.fit(f.request,f.view));driver.setVisible(f.request,true)
    local image=f.request.image
    assert(#f.materials==1 and image.material==f.materials[1])
    local tint=image.material.color
    assert(tint.r==1.5 and tint.g==1.5 and tint.b==1.5 and tint.a==1)
    assert(image.color.r==1 and image.color.a==1 and f.request.shade.color.a==1)
    assert(f.defaultMaterial.color.r==1 and f.defaultMaterial.writes==0)
    local red,alpha=0.25,0.6
    assert(red*tint.r==0.375 and alpha*tint.a==0.6)
    assert(f.material.renderQueue==2000 and f.renderer.sortingOrder==5 and image.enabled)
end

function test_skin_brightness_material_is_reused_and_restores_original_intensity(driver)
    local f=fixture(driver);f.ready()
    assert(driver.fit(f.request,f.view) and #f.materials==0)
    f.request.skinBrightness=200;driver.fit(f.request,f.view)
    local material=f.request.image.material
    for _=1,60 do driver.fit(f.request,f.view) end
    assert(#f.materials==1 and material.writes==1)
    f.request.skinBrightness=75;driver.fit(f.request,f.view)
    assert(material.color.r==0.75 and material.color.a==1)
    f.request.skinBrightness=100;driver.fit(f.request,f.view)
    assert(material.color.r==1 and #f.materials==1 and f.request.image.sprite==f.sprite)
end

function test_skin_brightness_disposal_destroys_only_the_owned_material_once(driver)
    local f=fixture(driver);f.ready();f.request.skinBrightness=125;driver.fit(f.request,f.view)
    local image=f.request.image;local material=image.material
    driver.dispose(f.request);driver.dispose(f.request)
    assert(material.destroyed and #f.destroyedMaterials==1)
    assert(image.material==f.defaultMaterial and not f.defaultMaterial.destroyed and not f.material.destroyed)
end

function test_skin_brightness_material_failure_keeps_the_existing_background_visible(driver)
    local f=fixture(driver);f.ready();f.request.skinBrightness=150
    local clone=UnityEngine.Material.Instantiate;local calls=0
    UnityEngine.Material.Instantiate=function() calls=calls+1;error('material temporarily unavailable') end
    assert(driver.fit(f.request,f.view));driver.setVisible(f.request,true)
    for _=1,5 do assert(driver.fit(f.request,f.view)) end
    assert(f.request.image.enabled and f.request.canvas.enabled and calls==1)
    assert(f.request.image.material==f.defaultMaterial and not f.request.shade)
    UnityEngine.Material.Instantiate=clone;f.request.skinBrightness=175
    assert(driver.fit(f.request,f.view) and f.request.image.material.color.r==1.75)
end

function test_skin_brightness_and_black_room_are_applied_when_the_image_finishes_loading(driver)
    local f=fixture(driver)
    local oldOpen,oldVisible,oldWatch,oldUnwatch=driver.isOpen,driver.isVisible,driver.watch,driver.unwatch
    driver.isOpen=function() return true end;driver.isVisible=function() return true end
    driver.watch=function() end;driver.unwatch=function() end
    local values={CodexHomeSkinBackgroundV1=1,CodexHomeSceneBrightnessV1=3,
        CodexHomeSkinImageBrightnessV1=150}
    local api=Controller.create(driver,{get=function(k,d)return values[k]==nil and d or values[k]end,
        set=function(k,v)values[k]=v end,save=function() end})
    f.view._heroSkinConfig={id=304805,live2dbg='304805'};api.attach(f.view,'main')
    local image
    for _,node in ipairs(f.nodes) do if node.loader and node.loader.path=='singlebg/characterskin/live2dbg/304805.png' then image=node end end
    assert(image and not image.image.enabled)
    image.image.sprite=f.sprite;image.loader.callback()
    assert(api.describe().views[1].visible and image.image.enabled and image.image.material.color.r==1.5)
    api.setSkinBrightness(200)
    assert(image.image.material.color.r==2 and #f.materials==1)
    assert(values.CodexHomeSceneBrightnessV1==3 and values.CodexHomeSkinImageBrightnessV1==200)
    api.setEnabled(false)
    driver.isOpen,driver.isVisible,driver.watch,driver.unwatch=oldOpen,oldVisible,oldWatch,oldUnwatch
end

function test_camera_fitting_caches_material_queries_and_never_edits_the_character(driver)
    local f=fixture(driver);f.ready()
    assert(driver.fit(f.request,f.view) and f.scans()==1 and f.projections()==2 and f.parents()==1)
    local canvas=f.request.canvas
    assert(canvas.renderMode==UnityEngine.RenderMode.WorldSpace and canvas.worldCamera==f.camera and canvas.overrideSorting)
    assert(canvas.sortingLayerID==0 and canvas.sortingOrder==4 and f.request.node.layer==11)
    assert(f.request.image.sprite==f.sprite and f.request.image.raycastTarget==false)
    assert(not f.request.image.enabled and not canvas.enabled)
    driver.setVisible(f.request,true)
    assert(canvas.enabled and f.request.image.enabled)
    assert(f.material.renderQueue==2000 and f.renderer.sortingOrder==5)
    f.camera.width=24
    assert(driver.fit(f.request,f.view) and f.scans()==1 and f.projections()==4 and f.parents()==1)
    local t=f.request.node.transform
    assert(t.width==24 and t.height==9 and t.scale[1]==1 and t.position[3]>6)
    assert(f.request.imageNode.transform.width==24 and f.request.imageNode.transform.height==13.5)
    driver.invalidate(f.request)
    assert(driver.fit(f.request,f.view) and f.scans()==2)
    driver.resetRendering(f.request)
    assert(not f.request.image.enabled and not canvas.enabled and f.request.metadata==nil)
    assert(not f.request.node.destroyed and not f.material.destroyed)
end

function test_illustration_source_uses_the_native_wardrobe_image_path(driver)
    local f=fixture(driver)
    f.request.source='illustration'
    driver.load(f.request,'313403',function() end)
    assert(f.request.loader.path=='singlebg/headicon_img/313403.png')
    assert(f.model.activeInHierarchy and f.renderer.enabled and f.material.renderQueue==2000)
end

function test_scene_shade_is_behind_the_art_and_does_not_receive_clicks(driver)
    local f=fixture(driver);f.ready();f.request.dimAlpha=0.65
    assert(driver.fit(f.request,f.view))
    local shade=f.request.shade
    assert(shade and shade.color.a==0.65 and not shade.raycastTarget and not shade.maskable)
    assert(f.request.shadeNode.firstSibling and f.request.shadeNode.transform.parent==f.request.node)
    assert(f.request.shadeNode.transform.width==16 and f.request.shadeNode.transform.height==9)
    driver.setVisible(f.request,true)
    assert(shade.enabled and f.request.image.enabled and f.renderer.enabled and f.model.activeInHierarchy)
    f.request.dimAlpha=0;driver.fit(f.request,f.view);driver.setVisible(f.request,true)
    assert(f.request.shade==shade and not shade.enabled and f.request.canvas.enabled and f.request.image.enabled)
    f.request.dimAlpha=0.82;driver.fit(f.request,f.view);driver.setVisible(f.request,true)
    assert(shade.color.a==0.82 and shade.enabled)
    driver.setVisible(f.request,false);assert(not shade.enabled and not f.request.canvas.enabled)
end

function test_portrait_art_covers_the_viewport_but_scene_shade_stays_viewport_sized(driver)
    local f=fixture(driver);f.sprite.rect={width=600,height=900};f.ready();f.request.dimAlpha=0.65
    assert(driver.fit(f.request,f.view))
    local image=f.request.imageNode.transform
    assert(image.width==16 and image.height==24)
    assert(f.request.node.transform.width==16 and f.request.node.transform.height==9)
    assert(f.request.shadeNode.transform.width==16 and f.request.shadeNode.transform.height==9)
    local node,loader=f.request.node,f.request.loader
    driver.dispose(f.request)
    assert(node.destroyed and loader.unloaded and f.request.shade==nil and f.request.shadeNode==nil)
    assert(f.renderer.enabled and f.model.activeInHierarchy and not f.material.destroyed)
end

function test_loader_stays_zero_sized_until_canvas_fitting(driver)
    local f=fixture(driver)
    driver.load(f.request,'313403',function() end)
    assert(f.request.loader.path=='singlebg/characterskin/live2dbg/313403.png')
    assert(f.request.node.transform.width==0 and f.request.node.transform.height==0)
    f.ready();f.request.image.enabled=true -- the native loader may enable Image
    assert(driver.isLoaded(f.request) and f.request.node.transform.width==0)
    driver.setVisible(f.request,false)
    assert(not f.request.image.enabled)
end

function test_canvas_follows_the_actual_character_camera_and_layer(driver)
    local f=fixture(driver);f.ready();assert(driver.fit(f.request,f.view))
    local oldCanvas=f.request.canvas
    f.model.layer=12;f.camera.cullingMask=4096
    assert(driver.fit(f.request,f.view) and f.request.node.layer==12 and f.scans()==2)
    local second={enabled=true,cullingMask=4096,gameObject={activeInHierarchy=true},nearClipPlane=0.1,farClipPlane=100,
        transform=f.camera.transform,ViewportToWorldPoint=f.camera.ViewportToWorldPoint,width=21}
    CameraMgr.instance.getUnitCamera=function() return second end
    assert(driver.fit(f.request,f.view) and f.request.canvas==oldCanvas and f.parents()==2)
    assert(oldCanvas.worldCamera==second and f.request.node.transform.width==21)
end

function test_pending_models_and_culled_cameras_do_not_create_a_canvas(driver)
    local f=fixture(driver);f.ready()
    f.model.activeInHierarchy=false
    local ready,reason=driver.fit(f.request,f.view)
    assert(not ready and reason=='model-inactive' and f.request.canvas==nil)
    f.model.activeInHierarchy=true;f.camera.cullingMask=0
    ready,reason=driver.fit(f.request,f.view)
    assert(not ready and reason=='camera-unavailable layer=11' and f.request.canvas==nil)
end

function test_canvas_disposal_only_releases_the_owned_background(driver)
    local f=fixture(driver);f.ready();assert(driver.fit(f.request,f.view))
    driver.setVisible(f.request,true)
    local node,image,canvas,loader=f.request.node,f.request.image,f.request.canvas,f.request.loader
    driver.dispose(f.request)
    assert(node.destroyed and loader.unloaded and not image.enabled and not canvas.enabled)
    assert(f.request.node==nil and f.request.canvas==nil)
    assert(not f.model.destroyed and not f.material.destroyed)
    driver.dispose(f.request) -- repeated close/destroy must be safe
end

function test_mixed_layers_use_engine_priority_instead_of_arbitrary_layer_ids(driver)
    local f=fixture(driver);f.ready()
    f.renderers.Length=4
    f.renderers[1]={enabled=true,gameObject={activeInHierarchy=true},sortingLayerID=-900,sortingOrder=-300,
        bounds=f.renderer.bounds}
    f.renderers[2]={enabled=true,gameObject={activeInHierarchy=true},sortingLayerID=7100,sortingOrder=13,
        bounds=f.renderer.bounds}
    f.renderers[3]={enabled=true,gameObject={activeInHierarchy=true},sortingLayerID=7100,sortingOrder=7,
        bounds=f.renderer.bounds}
    assert(driver.fit(f.request,f.view))
    assert(f.request.canvas.sortingLayerID==7100 and f.request.canvas.sortingOrder==6)
    assert(f.renderer.sortingLayerID==0 and f.renderer.sortingOrder==5 and not f.material.destroyed)
end

function test_canvas_retry_finishes_configuration_after_a_partial_setter_failure(driver)
    local f=fixture(driver);f.ready();f.request.node.failModeOnce=true
    assert(not pcall(driver.fit,f.request,f.view))
    driver.setVisible(f.request,true)
    assert(not f.request.canvas.enabled and not f.request.image.enabled)
    assert(driver.fit(f.request,f.view))
    driver.setVisible(f.request,true)
    assert(f.request.canvas.renderMode==UnityEngine.RenderMode.WorldSpace and f.request.canvas.enabled)
end

function test_particle_bounds_cannot_push_the_background_beyond_the_camera(driver)
    local f=fixture(driver);f.ready();f.renderers.Length=2
    f.renderers[1]={enabled=true,gameObject={activeInHierarchy=true},sortingLayerID=8,sortingOrder=0,
        bounds={center=Vector3(0,0,5),extents=Vector3(10000,10000,10000)}}
    assert(driver.fit(f.request,f.view))
    local depth=f.request.node.transform.position[3]
    assert(depth>6 and depth<f.camera.farClipPlane)
    assert(f.request.canvas.sortingLayerID==0 and f.request.canvas.sortingOrder==4)
end

function test_zero_scene_brightness_is_opaque_black_behind_the_untinted_skin(driver)
    local f=fixture(driver);f.ready();f.request.dimAlpha=1
    assert(driver.fit(f.request,f.view));driver.setVisible(f.request,true)
    local color=f.request.shade.color
    assert(color.r==0 and color.g==0 and color.b==0 and color.a==1)
    assert(f.request.shadeNode.firstSibling and f.request.shade.enabled)
    assert(f.request.image.color.r==1 and f.request.image.color.a==1 and f.renderer.enabled and f.request.image.enabled)
end

function test_unexported_canvas_enum_uses_the_native_enum_parse_path(driver)
    local f=fixture(driver);f.ready()
    local token=UnityEngine.RenderMode.WorldSpace
    UnityEngine.RenderMode=nil
    local oldBridge,oldSystem=rawget(_G,'tolua'),rawget(_G,'System')
    local reflected={}
    tolua={findtype=function(name)
        assert(name=='UnityEngine.RenderMode');return reflected
    end}
    System={Enum={Parse=function(kind,name)
        assert(kind==reflected and name=='WorldSpace');return token
    end}}
    assert(driver.fit(f.request,f.view))
    assert(f.request.canvas.renderMode==token)
    tolua,System=oldBridge,oldSystem
end

function test_unexported_sorting_layer_api_uses_a_typed_reflection_call(driver)
    local f=fixture(driver);f.ready()
    UnityEngine.SortingLayer=nil
    local oldBridge=rawget(_G,'tolua')
    local reflected,intType,calls,destroyed={},{},0,0
    tolua={findtype=function(name)
            if name=='UnityEngine.SortingLayer' then return reflected end
            if name=='System.Int32' then return intType end
        end,
        getmethod=function(kind,name,argumentType)
            assert(kind==reflected and name=='GetLayerValueFromID')
            assert(argumentType==intType,'ToLua reflection requires the method parameter types')
            return {Call=function(_,id) calls=calls+1;return id==0 and 0 or -100 end,
                Destroy=function() destroyed=destroyed+1 end}
        end}
    f.renderers.Length=2
    f.renderers[1]={enabled=true,gameObject={activeInHierarchy=true},sortingLayerID=7100,sortingOrder=4,
        bounds=f.renderer.bounds}
    assert(driver.fit(f.request,f.view))
    assert(f.request.canvas.sortingLayerID==7100 and calls==2 and destroyed==2)
    for _=1,35 do assert(driver.fit(f.request,f.view)) end
    assert(calls==2,'layer reflection must not run again on every periodic renderer scan')
    tolua=oldBridge
end

function test_interaction_effect_with_unavailable_sorting_layer_keeps_the_background(driver)
    local f=fixture(driver);f.ready()
    assert(driver.fit(f.request,f.view));driver.setVisible(f.request,true)
    local originalCanvas=f.request.canvas
    -- Clicking the model can activate a transient effect in an unexported
    -- layer, while the body renderer and previously fitted image stay valid.
    f.renderers.Length=2
    f.renderers[1]={enabled=true,gameObject={activeInHierarchy=true},sortingLayerID=948609311,sortingOrder=20,
        bounds=f.renderer.bounds}
    UnityEngine.SortingLayer=nil
    driver.invalidate(f.request)
    assert(driver.fit(f.request,f.view));driver.setVisible(f.request,true)
    assert(f.request.canvas==originalCanvas and originalCanvas.enabled and f.request.image.enabled)
    assert(originalCanvas.sortingLayerID==0 and originalCanvas.sortingOrder==4)
    assert(f.request.image.sprite==f.sprite and f.model.activeInHierarchy)
    for _=1,65 do assert(driver.fit(f.request,f.view)) end
    assert(f.request.canvas.enabled)
end

function test_initial_mixed_skin_without_sorting_reflection_anchors_to_the_body(driver)
    local f=fixture(driver);f.ready()
    local oldBridge,oldSystem=rawget(_G,'tolua'),rawget(_G,'System')
    tolua,System=nil,nil;UnityEngine.SortingLayer=nil
    f.renderers.Length=2
    f.renderers[1]={enabled=true,gameObject={activeInHierarchy=true},sortingLayerID=948609311,sortingOrder=-200,
        bounds=f.renderer.bounds}
    assert(driver.fit(f.request,f.view));driver.setVisible(f.request,true)
    assert(f.request.canvas.sortingLayerID==f.renderer.sortingLayerID)
    assert(f.request.canvas.sortingOrder==f.renderer.sortingOrder-1 and f.request.canvas.enabled)
    tolua,System=oldBridge,oldSystem
end

function test_inactive_or_camera_culled_effects_do_not_change_background_sorting(driver)
    local f=fixture(driver);f.ready();f.renderers.Length=3
    f.renderers[1]={enabled=false,gameObject={activeInHierarchy=true},sortingLayerID=7100,sortingOrder=-20,
        bounds=f.renderer.bounds}
    f.renderers[2]={enabled=true,gameObject={activeInHierarchy=true,layer=12},sortingLayerID=7100,sortingOrder=-20,
        bounds=f.renderer.bounds}
    assert(driver.fit(f.request,f.view))
    assert(f.request.canvas.sortingLayerID==0 and f.request.canvas.sortingOrder==4)
end

function test_loaded_image_and_brightness_render_without_native_background_interaction(driver)
    local f=fixture(driver)
    local oldOpen,oldVisible,oldWatch,oldUnwatch=driver.isOpen,driver.isVisible,driver.watch,driver.unwatch
    driver.isOpen=function() return true end
    driver.isVisible=function() return true end
    driver.watch=function() end;driver.unwatch=function() end
    local values={CodexHomeSkinBackgroundV1=1,CodexHomeSceneBrightnessV1=3}
    local api=Controller.create(driver,{
        get=function(k,d) return values[k]==nil and d or values[k] end,
        set=function(k,v) values[k]=v end,save=function() end})
    f.view._heroSkinConfig={id=304805,live2d='304805_yl',live2dbg='304805'}
    api.attach(f.view,'main')
    local function imageFor(path)
        for _,node in ipairs(f.nodes) do
            if node.loader and node.loader.path==path then return node end
        end
        error('no image loader for '..path)
    end
    local function shadeFor(root)
        for _,node in ipairs(f.nodes) do
            if node.name=='sceneDimming' and node.transform.parent==root then return node.image end
        end
        error('scene backing missing')
    end
    local dynamic=imageFor('singlebg/characterskin/live2dbg/304805.png')
    local dynamicRoot=dynamic.transform.parent
    dynamic.image.sprite=f.sprite
    -- Capture the actual SingleImage callback rather than clicking the model.
    dynamic.loader.callback()
    assert(api.describe().views[1].visible and dynamicRoot.canvas.enabled)
    assert(shadeFor(dynamicRoot).color.a==1)
    local art=imageFor('singlebg/headicon_img/304805.png')
    assert(art and not art.image.enabled)
    art.image.sprite=f.sprite;art.loader.callback()
    api.setSource('illustration')
    local artRoot=art.transform.parent
    assert(artRoot.canvas.enabled and not dynamicRoot.canvas.enabled)
    api.setBrightness(0)
    assert(not shadeFor(artRoot).enabled and artRoot.canvas.enabled)
    api.setBrightness(3)
    assert(shadeFor(artRoot).color.a==1 and shadeFor(artRoot).enabled)
    assert(f.renderer.enabled and f.model.activeInHierarchy)
    api.setEnabled(false)
    assert(dynamicRoot.destroyed and artRoot.destroyed)
    driver.isOpen,driver.isVisible,driver.watch,driver.unwatch=oldOpen,oldVisible,oldWatch,oldUnwatch
end
