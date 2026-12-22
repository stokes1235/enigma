-- The independent background uses the client's Image/Canvas rendering path.
-- The native character, materials, weather and saved scene are left intact.
local Driver = {}
local traceWriter, traceInitialized

local function alive(value) return value and not gohelper.isNil(value) end

local function reflectedType(name, assembly)
    -- Use the same enum/type reflection path as native UnityVideoPlayer. Some
    -- engine types are present in IL2CPP but have no generated Lua wrapper.
    pcall(require, "tolua.reflection")
    local bridge, system = rawget(_G, "tolua"), rawget(_G, "System")
    local result
    if bridge and bridge.findtype then
        local ok, value = pcall(bridge.findtype, name)
        if ok then result = value end
    end
    if not result and system and system.Type then
        result = system.Type.GetType(name .. ", " .. assembly) or system.Type.GetType(name .. ", UnityEngine")
    end
    return result
end

local function worldSpaceMode()
    local ok, mode = pcall(function()
        local engineType = reflectedType("UnityEngine.RenderMode", "UnityEngine.UIModule")
        if engineType then return System.Enum.Parse(engineType, "WorldSpace") end
    end)
    if ok and mode and type(mode) ~= "number" then return mode end
    -- An exported enum object is also valid. A raw integer is never accepted
    -- by this client's Canvas setter, even though its numerical value is 2.
    ok, mode = pcall(function() return UnityEngine.RenderMode.WorldSpace end)
    if ok and mode and type(mode) ~= "number" then return mode end
    error("WorldSpace RenderMode enum unavailable")
end

local function sortingValue(id)
    local ok, value = pcall(function() return UnityEngine.SortingLayer.GetLayerValueFromID(id) end)
    if ok and type(value) == "number" then return value end
    ok, value = pcall(function()
        local engineType = reflectedType("UnityEngine.SortingLayer", "UnityEngine.CoreModule")
        local argumentType = reflectedType("System.Int32", "mscorlib")
        local bridge = rawget(_G, "tolua")
        if not engineType or not argumentType or not bridge or not bridge.getmethod then return end
        -- LuaMethod stores the supplied parameter types. Omitting Int32
        -- creates a zero-argument call even when the reflected method exists.
        local method = bridge.getmethod(engineType, "GetLayerValueFromID", argumentType)
        if method then
            local called, result = pcall(method.Call, method, id)
            pcall(method.Destroy, method)
            if called and type(result) == "number" then return result end
        end
    end)
    if ok and type(value) == "number" then return value end
    return nil
end

function Driver.log(message)
    if not traceInitialized then
        traceInitialized = true
        local ok, writer = pcall(function()
            local ffi = require("ffi")
            pcall(ffi.cdef, "void ultimate_hook_log(const char *message);")
            local lib = ffi.load("ultimate-skip-hook.dll")
            return function(text) lib.ultimate_hook_log(text .. "\r\n") end
        end)
        if ok then traceWriter = writer end
    end
    local text = "[HomeSkinBackground] " .. tostring(message)
    if traceWriter then pcall(traceWriter, text) end
    local logger = rawget(_G, "logNormal")
    if logger then pcall(logger, text) end
end

function Driver.now()
    local unity = rawget(_G, "UnityEngine")
    return unity and unity.Time and unity.Time.realtimeSinceStartup or os.clock()
end

function Driver.classes()
    return { { cls=rawget(_G, "MainHeroView"), kind="main" },
        { cls=rawget(_G, "MainThumbnailHeroView"), kind="thumbnail" } }
end

function Driver.discover()
    local result = {}
    local manager, names = rawget(_G, "ViewMgr"), rawget(_G, "ViewName")
    if not manager or not manager.instance or not names then return result end
    for _, item in ipairs({ {name=names.MainView,kind="main"},
        {name=names.MainThumbnailView,kind="thumbnail"} }) do
        if item.name and manager.instance:isOpen(item.name) then
            local container = manager.instance:getContainer(item.name)
            local view
            if container then
                if item.kind == "main" and container.getMainHeroView then
                    view = container:getMainHeroView()
                elseif item.kind == "thumbnail" then view = container._heroView end
            end
            -- BaseView sets _has_onOpen before calling onOpen. The result flag
            -- distinguishes a completed onOpen from loading or failed setup.
            if view and view._has_onOpen == true and view._tryCallResultDict
                and view._tryCallResultDict.onOpen == true and view.viewContainer == container
                and view.viewGO == container.viewGO and alive(view.viewGO)
                and alive(view._golightspine) and view._lightSpine then
                item.view = view
                result[#result + 1] = item
            end
        end
    end
    return result
end

function Driver.isOpen(view) return view._has_onOpen ~= false end

function Driver.getSkin(view)
    local skin = view._heroSkinConfig
    if skin and (not view._skinId or skin.id == view._skinId) then return skin end
end

function Driver.createRequest(view)
    local node = gohelper.create2d(view.viewGO, "homeSkinBackgroundCanvas")
    local ok, request = pcall(function()
        recthelper.setWidth(node.transform, 0)
        recthelper.setHeight(node.transform, 0)
        local imageNode = gohelper.create2d(node, "skinBackgroundImage")
        local image = gohelper.onceAddComponent(imageNode, gohelper.Type_Image)
        image.raycastTarget, image.enabled, image.maskable = false, false, false
        -- SingleImage may enable its Image when a load completes. A zero-sized
        -- loader cannot flash over the home UI before it has its own canvas.
        recthelper.setWidth(imageNode.transform, 0)
        recthelper.setHeight(imageNode.transform, 0)
        return { node=node, imageNode=imageNode, image=image, loader=gohelper.getSingleImage(imageNode) }
    end)
    if not ok then gohelper.destroy(node); error(request) end
    return request
end

function Driver.load(request, background, callback)
    request.path = request.source == "illustration" and ResUrl.getHeadIconImg(background)
        or ResUrl.getCharacterSkinLive2dBg(background)
    request.loader:LoadImage(request.path, callback)
end

Driver.prefetch = Driver.load

function Driver.isLoaded(request)
    return alive(request.image) and alive(request.image.sprite)
        and alive(request.image.sprite.texture)
end

function Driver.setVisible(request, visible)
    visible = visible and request.canvasConfigured == true
    if alive(request.canvas) then request.canvas.enabled = visible end
    if alive(request.image) then request.image.enabled = visible end
    if alive(request.shade) then request.shade.enabled = visible and (request.dimAlpha or 0) > 0 end
end

local function releaseBrightnessMaterial(request)
    local material = request.brightnessMaterial
    if alive(material) then
        if alive(request.image) then
            pcall(function() request.image.material = request.brightnessOriginalMaterial end)
        end
        pcall(function() UnityEngine.Object.Destroy(material) end)
    end
    request.brightnessMaterial, request.brightnessOriginalMaterial, request.brightnessColor = nil, nil, nil
    request.brightnessApplied = nil
end

local function applyImageBrightness(request)
    local percent = request.skinBrightness or 100
    if percent == 100 and not alive(request.brightnessMaterial) then
        request.brightnessErrorPercent = nil
        return 100
    end
    if request.brightnessErrorPercent == percent then return 100 end
    local ok, reason = pcall(function()
        if not alive(request.brightnessMaterial) then
            local original = request.image.material
            if not alive(original) then error("background UI material unavailable") end
            -- Use the client's existing material-cloning API. Only this
            -- extension's Image receives the instance, never the character.
            local material = UnityEngine.Material.Instantiate(original)
            if not alive(material) then error("background UI material clone unavailable") end
            request.brightnessOriginalMaterial, request.brightnessMaterial = original, material
            if not material:HasProperty("_Color") then error("background shader tint unavailable") end
            request.brightnessColor = material:GetColor("_Color")
        end
        local material = request.brightnessMaterial
        if request.brightnessApplied ~= percent then
            -- Image.color is vertex Color32, which clamps RGB above 1. Keep
            -- that tint white and apply gain through the shader uniform.
            local base, gain = request.brightnessColor, percent / 100
            material:SetColor("_Color", Color.New(base.r*gain, base.g*gain, base.b*gain, base.a))
            request.brightnessApplied = percent
        end
        if request.image.material ~= material then request.image.material = material end
    end)
    if ok then return percent end
    releaseBrightnessMaterial(request)
    request.brightnessErrorPercent = percent
    Driver.log("skin brightness unavailable: " .. tostring(reason))
    return 100
end

function Driver.dispose(request)
    Driver.setVisible(request, false)
    releaseBrightnessMaterial(request)
    if request.loader then pcall(request.loader.UnLoadImage, request.loader) end
    if alive(request.node) then gohelper.destroy(request.node) end
    request.node, request.loader, request.image, request.canvas = nil, nil, nil, nil
    request.imageNode, request.shade, request.shadeNode = nil, nil, nil
    request.metadata, request.planeCamera, request.canvasConfigured = nil, nil, nil
    request.sortingModel, request.sortingValues = nil, nil
end

function Driver.resetRendering(request)
    Driver.setVisible(request, false)
    request.metadata = nil
end

function Driver.invalidate(request) request.metadata = nil end

function Driver.watch(callback, state)
    local beat = rawget(_G, "LateUpdateBeat")
    if not beat then error("LateUpdateBeat unavailable") end
    beat:Add(callback, state)
end
function Driver.unwatch(callback, state)
    local beat = rawget(_G, "LateUpdateBeat")
    if beat then beat:Remove(callback, state) end
end

function Driver.isVisible(view, kind, state)
    if not state.rootVisible then return false, "root-hidden" end
    local container = view.viewContainer
    if container and container._isVisible == false then return false, "container-hidden" end
    if container and container._canvasGroup and container._canvasGroup.alpha <= 0 then return false, "container-alpha=0" end
    if state.frame or view._showInScene == false then return false, "weather-frame" end
    if view._isSpineCleared then return false, "character-cleared" end
    if not alive(view.viewGO) or not view.viewGO.activeInHierarchy then return false, "view-inactive" end
    if not alive(view._golightspine) or not view._golightspine.activeInHierarchy then return false, "character-inactive" end
    if view._canvasGroupForVoice and view._canvasGroupForVoice.alpha <= 0 then return false, "view-alpha=0" end
    local own = kind == "thumbnail" and ViewName.MainThumbnailView or ViewName.MainView
    if kind == "main" and ViewMgr.instance:isOpen(ViewName.MainThumbnailView) then return false, "thumbnail-open" end
    for _, name in ipairs(ViewMgr.instance:getOpenViewNameList()) do
        if name ~= own then
            local setting = ViewMgr.instance:getSetting(name)
            local blur = setting and tonumber(setting.bgBlur)
            if setting and (setting.viewType == ViewType.Full or (blur and blur > 0)) then
                return false, "overlay=" .. tostring(name)
            end
        end
    end
    return true
end

local function cameraFor(layer)
    local bitops = bit or require("bit")
    for _, camera in ipairs({ CameraMgr.instance:getUnitCamera() or false, CameraMgr.instance:getMainCamera() or false }) do
        if alive(camera) and camera.enabled and camera.gameObject.activeInHierarchy
            and bitops.band(camera.cullingMask, bitops.lshift(1, layer)) ~= 0 then return camera end
    end
end

local function rendersLayer(camera, layer)
    if layer == nil then return true end
    local bitops = bit or require("bit")
    return bitops.band(camera.cullingMask, bitops.lshift(1, layer)) ~= 0
end

function Driver.coverSize(width, height, imageWidth, imageHeight)
    if width <= 0 or height <= 0 or imageWidth <= 0 or imageHeight <= 0 then
        error("invalid background or camera dimensions")
    end
    local scale = math.max(width / imageWidth, height / imageHeight)
    return imageWidth * scale, imageHeight * scale
end

function Driver.fit(request, view)
    if not view._lightSpine then return false, "model-loading" end
    local model = view._lightSpine:getSpineGo()
    if not alive(model) or not model.activeInHierarchy then return false, "model-inactive" end
    local camera = cameraFor(model.layer)
    if not camera then return false, "camera-unavailable layer=" .. tostring(model.layer) end
    request.frame = (request.frame or 0) + 1
    local metadata = request.metadata
    if not metadata or metadata.model ~= model or metadata.camera ~= camera
        or metadata.layer ~= model.layer or request.frame % 30 == 0 then
        local renderers = model:GetComponentsInChildren(typeof(UnityEngine.Renderer))
        if not renderers or renderers.Length == 0 then return false, "renderers-loading" end
        local order, sortingLayer, depth = nil, nil, camera.nearClipPlane
        local layers, layerOrder = {}, {}
        if request.sortingModel ~= model then
            request.sortingModel, request.sortingValues = model, {}
        end
        local values = request.sortingValues
        local function layerValue(id)
            if values[id] == nil then values[id] = sortingValue(id) or false end
            return values[id] ~= false and values[id] or nil
        end
        local forward = camera.transform.forward
        for index = 0, renderers.Length - 1 do
            local renderer = renderers[index]
            if alive(renderer) and renderer.enabled and renderer.gameObject.activeInHierarchy
                and rendersLayer(camera, renderer.gameObject.layer) then
                local layer, rendererOrder = renderer.sortingLayerID, renderer.sortingOrder
                if layerOrder[layer] == nil then layers[#layers+1] = layer end
                layerOrder[layer] = math.min(layerOrder[layer] or rendererOrder, rendererOrder)
                local bounds = renderer.bounds
                local center = camera.transform:InverseTransformPoint(bounds.center)
                local extent = bounds.extents
                local edge = center.z + math.abs(forward.x) * extent.x
                    + math.abs(forward.y) * extent.y + math.abs(forward.z) * extent.z
                -- Particle systems can have enormous lifetime bounds. They
                -- still participate in sorting, but cannot push the Canvas
                -- outside the camera's visible depth range.
                local margin = math.max(0.05, camera.farClipPlane * 0.001)
                if edge == edge and edge < camera.farClipPlane-margin then depth = math.max(depth, edge)
                elseif center.z == center.z and center.z < camera.farClipPlane-margin then
                    depth = math.max(depth, center.z)
                end
            end
        end
        if #layers == 0 then return false, "renderers-inactive" end
        sortingLayer = layers[1]
        local unresolved = false
        if #layers > 1 then
            for _, layer in ipairs(layers) do
                local candidate, current = layerValue(layer), layerValue(sortingLayer)
                if candidate == nil or current == nil then unresolved = true
                elseif candidate < current then sortingLayer = layer end
            end
        end
        if unresolved then
            -- Click/voice effects may temporarily introduce a layer omitted
            -- from Lua reflection. Anchor to the native body renderer instead
            -- of disabling an otherwise valid background. IDs are not ranks.
            local ok, body = pcall(function() return view._lightSpine:getRenderer() end)
            if ok and alive(body) and layerOrder[body.sortingLayerID] ~= nil then
                sortingLayer = body.sortingLayerID
            end
            if not request.sortingFallbackLogged then
                request.sortingFallbackLogged = true
                Driver.log("sorting fallback body-layer=" .. tostring(sortingLayer) .. " reflection unavailable")
            end
        end
        order = layerOrder[sortingLayer]
        metadata = { model=model, camera=camera, layer=model.layer, order=math.max(-32768,order-1),
            sortingLayer=sortingLayer, depth=math.min(camera.farClipPlane-0.01, depth+math.max(0.05,depth*0.01)) }
        request.metadata = metadata
    end
    local depth = metadata.depth
    if depth >= camera.farClipPlane then error("background lies beyond camera range") end
    local transform = request.node.transform
    if request.planeCamera ~= camera then
        transform:SetParent(camera.transform, false)
        request.planeCamera = camera
    end
    if not alive(request.canvas) then
        request.canvas = gohelper.onceAddComponent(request.node, typeof(UnityEngine.Canvas))
        request.canvas.enabled = false
        request.canvasConfigured = false
    end
    if not request.canvasConfigured then
        request.canvas.renderMode = worldSpaceMode()
        request.canvas.overrideSorting = true
        request.canvasConfigured = true
    end
    request.canvas.worldCamera = camera
    request.canvas.sortingLayerID, request.canvas.sortingOrder = metadata.sortingLayer, metadata.order
    request.node.layer = model.layer
    transform.anchorMin, transform.anchorMax, transform.pivot = Vector2(0.5,0.5), Vector2(0.5,0.5), Vector2(0.5,0.5)
    local bottom = camera.transform:InverseTransformPoint(camera:ViewportToWorldPoint(Vector3(0,0,depth)))
    local top = camera.transform:InverseTransformPoint(camera:ViewportToWorldPoint(Vector3(1,1,depth)))
    local rect = request.image.sprite.rect
    local viewportWidth, viewportHeight = top.x-bottom.x, top.y-bottom.y
    local width, height = Driver.coverSize(viewportWidth, viewportHeight, rect.width, rect.height)
    recthelper.setWidth(transform, viewportWidth)
    recthelper.setHeight(transform, viewportHeight)
    transformhelper.setLocalPos(transform, (top.x+bottom.x)/2, (top.y+bottom.y)/2, depth)
    transformhelper.setLocalRotation(transform, 0,0,0)
    transformhelper.setLocalScale(transform, 1,1,1)
    local imageTransform = request.imageNode.transform
    request.imageNode.layer = model.layer
    imageTransform.anchorMin, imageTransform.anchorMax, imageTransform.pivot = Vector2(0.5,0.5), Vector2(0.5,0.5), Vector2(0.5,0.5)
    recthelper.setWidth(imageTransform, width)
    recthelper.setHeight(imageTransform, height)
    transformhelper.setLocalPos(imageTransform, 0,0,0)
    transformhelper.setLocalRotation(imageTransform, 0,0,0)
    transformhelper.setLocalScale(imageTransform, 1,1,1)
    local dim = request.dimAlpha or 0
    if dim > 0 and not alive(request.shade) then
        request.shadeNode = gohelper.create2d(request.node, "sceneDimming")
        recthelper.setWidth(request.shadeNode.transform, 0)
        recthelper.setHeight(request.shadeNode.transform, 0)
        request.shade = gohelper.onceAddComponent(request.shadeNode, gohelper.Type_Image)
        request.shade.enabled, request.shade.raycastTarget, request.shade.maskable = false, false, false
        request.shadeNode.transform:SetAsFirstSibling()
    end
    if alive(request.shade) then
        request.shade.color = Color.New(0,0,0,dim)
        request.shadeNode.layer = model.layer
        local shadeTransform = request.shadeNode.transform
        shadeTransform.anchorMin, shadeTransform.anchorMax, shadeTransform.pivot = Vector2(0.5,0.5), Vector2(0.5,0.5), Vector2(0.5,0.5)
        recthelper.setWidth(shadeTransform, viewportWidth)
        recthelper.setHeight(shadeTransform, viewportHeight)
        transformhelper.setLocalPos(shadeTransform, 0,0,0)
        transformhelper.setLocalRotation(shadeTransform, 0,0,0)
        transformhelper.setLocalScale(shadeTransform, 1,1,1)
    end
    local imageBrightness = applyImageBrightness(request)
    request.info = "world-canvas layer=" .. tostring(model.layer) .. " order=" .. tostring(metadata.order)
        .. " image=" .. tostring(rect.width) .. "x" .. tostring(rect.height)
        .. " scene-alpha=" .. tostring(dim)
        .. " image-brightness=" .. tostring(imageBrightness) .. "%"
    return true
end

return Driver
