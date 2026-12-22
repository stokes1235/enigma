-- UI lifecycle controller. Rendering is supplied separately so it can be
-- exercised without a running Unity client.
local Controller = {}
local DIM_ALPHA = { [0]=0, [1]=0.65, [2]=0.82, [3]=1 }
local SKIN_BRIGHTNESS = { [50]=true, [75]=true, [100]=true, [125]=true, [150]=true, [175]=true, [200]=true }

local function pack(...) return { n = select("#", ...), ... } end

function Controller.create(driver, preferences)
    local api = {}
    local states = setmetatable({}, { __mode = "k" })
    local terminated = setmetatable({}, { __mode = "k" })
    local key = "CodexHomeSkinBackgroundV1"
    local sourceKey = "CodexHomeSkinBackgroundSourceV1"
    local brightnessKey = "CodexHomeSceneBrightnessV1"
    local skinBrightnessKey = "CodexHomeSkinImageBrightnessV1"

    function api.isEnabled()
        return preferences.get(key, 0) == 1
    end

    function api.getSource()
        return preferences.get(sourceKey, 1) == 0 and "illustration" or "l2d"
    end

    function api.getBrightness()
        local value = preferences.get(brightnessKey, 1)
        return DIM_ALPHA[value] and value or 1
    end

    function api.getDimAlpha()
        return DIM_ALPHA[api.getBrightness()]
    end

    function api.getSkinBrightness()
        local value = preferences.get(skinBrightnessKey, 100)
        return SKIN_BRIGHTNESS[value] and value or 100
    end

    function api.backgroundFor(skin, source)
        source = source or api.getSource()
        if not skin then return source end
        if source == "illustration" then
            if tonumber(skin.id) and tonumber(skin.id) > 0 then return source, tostring(skin.id) end
        elseif skin.live2dbg and skin.live2dbg ~= "" then
            return source, tostring(skin.live2dbg)
        end
        return source
    end

    local function log(message)
        if driver.log then pcall(driver.log, message) end
    end

    local function status(state, value, detail)
        local text = value .. (detail and (" " .. tostring(detail)) or "")
        if state.status ~= text then
            state.status = text
            log(state.kind .. " " .. (state.identity or "skin=pending") .. " " .. text)
        end
    end

    local function selectEntry(state, entry)
        if state.entry ~= entry and state.request then pcall(driver.setVisible, state.request, false) end
        state.entry = entry
        state.request, state.identity = entry and entry.request, entry and entry.identity
        state.loaded, state.failed = entry and entry.loaded or false, entry and entry.failed or false
        state.error = entry and entry.error
        state.visible = false
    end

    local function release(state)
        local entries = state.cache or {}
        state.cache, state.skinId = {}, nil
        selectEntry(state, nil)
        for _, entry in pairs(entries) do
            entry.disposed = true
            pcall(driver.dispose, entry.request)
        end
        state.failedIdentity = nil
    end

    local function report(state, reason)
        state.error = tostring(reason)
        if state.entry then state.entry.error = state.error end
        status(state, "failed", state.error)
    end

    local function hide(state)
        state.visible = false
        if state.request then pcall(driver.setVisible, state.request, false) end
    end

    local guardedRefresh

    local function loadEntry(state, skin, source, background, prefetch)
        local entry = {source=source, loaded=false,
            identity=tostring(skin.id) .. ":" .. (source == "illustration" and "illustration:" or "") .. background,
            started=driver.now and driver.now()}
        state.cache[source] = entry
        local created, request = pcall(driver.createRequest, state.view)
        if not created then
            entry.failed, entry.error = true, tostring(request)
            if not prefetch then selectEntry(state, entry) end
            return entry
        end
        entry.request = request
        request.source, request.dimAlpha, request.skinBrightness = source, api.getDimAlpha(), api.getSkinBrightness()
        if not prefetch then
            selectEntry(state, entry)
            status(state, "loading", "source=" .. source .. " background=" .. background)
        end
        local loader = prefetch and driver.prefetch or driver.load
        local ok, reason = pcall(loader, request, background, function()
            -- An inactive source stays cached and hidden. A completion from a
            -- previous skin or a closed view cannot revive its Canvas.
            if entry.disposed or not state.open or state.cache[source] ~= entry or not api.isEnabled() then return end
            local success, loaded = pcall(driver.isLoaded, request)
            entry.loaded, entry.failed = success and loaded == true, not success or loaded ~= true
            if entry.failed then entry.error = tostring(success and "background image did not load" or loaded) end
            pcall(driver.setVisible, request, false)
            if state.entry == entry then guardedRefresh(state, false) end
        end)
        if not ok then entry.failed, entry.error = true, tostring(reason) end
        return entry
    end

    local function refresh(state, retry)
        if not state.open then return end
        -- A discovered view may already have registered its original callback
        -- before this extension loaded. Read its native menu flag as well.
        if state.view._mainViewVisible ~= nil then state.menuVisible = state.view._mainViewVisible ~= false end
        if retry then
            state.controlsFailed = nil
        end
        if driver.updateControls and not state.controlsFailed then
            local ok, reason = pcall(driver.updateControls, state.view, state.kind, api, state)
            if not ok then
                state.controlsFailed = true
                if driver.disposeControls then pcall(driver.disposeControls, state.view) end
                log(state.kind .. " background button unavailable: " .. tostring(reason))
            end
        end
        if not api.isEnabled() then
            release(state)
            status(state, "disabled")
            return
        end
        local skin = driver.getSkin(state.view)
        if state.skinId ~= (skin and skin.id) then
            release(state)
            state.skinId = skin and skin.id
        end
        local source, background = api.backgroundFor(skin)
        if not background then
            selectEntry(state, nil)
            status(state, skin and "no-skin-background" or "waiting-skin")
            return
        end
        local entry = state.cache[source]
        if entry and retry then
            if entry.failed and not entry.loaded then
                if state.entry == entry then selectEntry(state, nil) end
                entry.disposed = true
                pcall(driver.dispose, entry.request)
                state.cache[source], entry = nil, nil
            else
                entry.failed, entry.error = false, nil
                if driver.invalidate then driver.invalidate(entry.request) end
            end
        end
        if not entry then entry = loadEntry(state, skin, source, background, false) end
        selectEntry(state, entry)
        if entry.failed then
            hide(state); report(state, entry.error); return
        end
        state.request.dimAlpha = api.getDimAlpha()
        state.request.skinBrightness = api.getSkinBrightness()
        if not entry.loaded then
            -- Some SingleImage versions populate the Image without invoking a
            -- supplied callback. The texture is also checked on LateUpdate.
            entry.loaded = driver.isLoaded(state.request) == true
        end
        state.loaded = entry.loaded
        if not entry.loaded then
            hide(state)
            if entry.started and not entry.warned and driver.now() - entry.started >= 30 then
                entry.warned = true
                status(state, "waiting-image", state.request.path or "load did not complete in 30s")
            end
            return
        end
        local visible, reason = driver.isVisible(state.view, state.kind, state)
        if not visible then hide(state); status(state, "hidden", reason); return end
        local ok, ready, waiting = pcall(driver.fit, state.request, state.view)
        if not ok then
            hide(state)
            state.failed, entry.failed = true, true
            if driver.resetRendering then pcall(driver.resetRendering, state.request) end
            report(state, ready)
            return
        end
        state.visible = ready == true
        driver.setVisible(state.request, state.visible)
        status(state, state.visible and "visible" or "waiting-render", state.visible and state.request.info or waiting)
        -- Decode the alternate source once while the current one is visible.
        -- Both requests are released together when the skin or view changes.
        if state.visible and driver.prefetch then
            local alternate = source == "l2d" and "illustration" or "l2d"
            local _, otherBackground = api.backgroundFor(skin, alternate)
            if otherBackground and not state.cache[alternate] then
                loadEntry(state, skin, alternate, otherBackground, true)
            end
        end
    end

    guardedRefresh = function(state, retry)
        -- SingleImage can complete synchronously when Unity already has the
        -- texture. The current refresh consumes that result without recursion.
        if state.refreshing then return end
        state.refreshing = true
        local ok, reason = pcall(refresh, state, retry)
        state.refreshing = false
        if not ok then
            local identity = state.identity
            release(state)
            state.failed, state.visible, state.failedIdentity = true, false, identity
            report(state, reason)
        end
    end

    local function ensure(view, kind)
        local state = states[view]
        if not state then
            state = { view = view, kind = kind, menuVisible = true, rootVisible = true, cache={} }
            states[view] = state
        end
        return state
    end

    local function close(view, terminal)
        if terminal then terminated[view] = true end
        local state = states[view]
        if not state then return end
        state.open = false
        if state.tick then pcall(driver.unwatch, state.tick, state) end
        if driver.disposeControls then pcall(driver.disposeControls, view) end
        release(state)
        states[view] = nil
        log(state.kind .. " detached")
    end

    function api.attach(view, kind)
        if terminated[view] then return end
        local state = ensure(view, kind)
        if state.open then return end
        state.open, state.menuVisible, state.rootVisible = true, true, true
        state.frame = view._showInScene == false
        if not state.tick then
            state.tick = function()
                if driver.isOpen and not driver.isOpen(view) then close(view, true)
                else guardedRefresh(state, false) end
            end
            local ok, reason = pcall(driver.watch, state.tick, state)
            if not ok then
                state.tick = nil
                state.open = false
                report(state, reason)
                return
            end
        end
        log(kind .. " attached")
        guardedRefresh(state, true)
    end

    function api.reconcile()
        if driver.classes then
            for _, item in ipairs(driver.classes()) do api.install(item.cls, item.kind) end
        end
        if driver.discover then
            local views = driver.discover()
            for _, item in ipairs(views) do api.attach(item.view, item.kind) end
            if api.discovered ~= #views then
                api.discovered = #views
                log("discovery open-views=" .. tostring(#views))
            end
        end
    end

    local function discovery()
        local ok, reason = pcall(api.reconcile)
        if not ok and api.discoveryError ~= tostring(reason) then
            api.discoveryError = tostring(reason)
            log("discovery failed " .. api.discoveryError)
        end
    end

    local function syncDiscovery()
        discovery()
        if not driver.discover then return end
        if api.isEnabled() and not api.discoveryTick then
            local ticks = 0
            local callback = function()
                ticks = ticks + 1
                if ticks % 30 == 0 then discovery() end
            end
            local ok, reason = pcall(driver.watch, callback, api)
            if ok then api.discoveryTick = callback
            else log("discovery watch failed " .. tostring(reason)) end
        elseif not api.isEnabled() and api.discoveryTick then
            pcall(driver.unwatch, api.discoveryTick, api)
            api.discoveryTick = nil
        end
    end

    function api.start(build)
        log("service build=" .. tostring(build) .. " enabled=" .. tostring(api.isEnabled()))
        syncDiscovery()
    end

    function api.setEnabled(value)
        preferences.set(key, value and 1 or 0)
        preferences.save()
        log("toggle enabled=" .. tostring(value == true))
        syncDiscovery()
        for _, state in pairs(states) do guardedRefresh(state, true) end
    end

    function api.setSource(value)
        if value ~= "illustration" and value ~= "l2d" then return false end
        if api.getSource() == value then return true end
        preferences.set(sourceKey, value == "illustration" and 0 or 1)
        preferences.save()
        log("source=" .. value)
        syncDiscovery()
        for _, state in pairs(states) do guardedRefresh(state, true) end
        return true
    end

    function api.setBrightness(value)
        if not DIM_ALPHA[value] then return false end
        if api.getBrightness() == value then return true end
        preferences.set(brightnessKey, value)
        preferences.save()
        log("room-brightness=" .. tostring(value) .. " scene-alpha=" .. tostring(DIM_ALPHA[value]))
        syncDiscovery()
        for _, state in pairs(states) do guardedRefresh(state, false) end
        return true
    end

    function api.setSkinBrightness(value)
        if not SKIN_BRIGHTNESS[value] then return false end
        if api.getSkinBrightness() == value then return true end
        preferences.set(skinBrightnessKey, value)
        preferences.save()
        log("skin-brightness=" .. tostring(value) .. "%")
        syncDiscovery()
        for _, state in pairs(states) do guardedRefresh(state, false) end
        return true
    end

    function api.describe()
        local result = { enabled = api.isEnabled(), source = api.getSource(), brightness = api.getBrightness(),
            skinBrightness = api.getSkinBrightness(), views = {} }
        for _, state in pairs(states) do
            table.insert(result.views, { kind = state.kind, identity = state.identity,
                loaded = state.loaded == true, visible = state.visible == true, error = state.error })
            result.views[#result.views].status = state.status
        end
        return result
    end

    function api.install(cls, kind)
        if type(cls) ~= "table" then return false end
        if rawget(cls, "_homeSkinBackgroundInstalled") then return true end
        cls._homeSkinBackgroundInstalled = true
        log(kind .. " class installed")

        local function after(name, callback)
            local original = cls[name]
            if type(original) ~= "function" then return end
            cls[name] = function(view, ...)
                local result = pack(original(view, ...))
                local ok, reason = pcall(callback, view, ...)
                if not ok then
                    local state = states[view]
                    if state then close(view); report(state, reason) end
                end
                return unpack(result, 1, result.n)
            end
        end

        after("onOpen", function(view)
            terminated[view] = nil
            api.attach(view, kind)
        end)
        for _, name in ipairs({ "_updateHero", "_onLightSpineLoaded", "_onScreenResize", "_onBodyChange" }) do
            after(name, function(view)
                local state = states[view]
                if state then guardedRefresh(state, true) end
            end)
        end
        after("showInScene", function(view)
            local state = states[view]
            if state then state.frame = false; guardedRefresh(state, false) end
        end)
        after("showInFrame", function(view)
            local state = states[view]
            if state then state.frame = true; guardedRefresh(state, false) end
        end)
        after("_setViewVisible", function(view, visible)
            local state = states[view]
            if state then state.menuVisible = visible ~= false; guardedRefresh(state, false) end
        end)
        after("_setViewRootVisible", function(view, visible)
            local state = states[view]
            if state then state.rootVisible = visible ~= false; guardedRefresh(state, false) end
        end)
        for _, name in ipairs({ "_onOpenFullView", "_onOpenFullViewFinish", "_onCloseFullView",
            "_onOpenView", "_onCloseView", "_onCloseViewFinish", "_hideLightSpineVisible" }) do
            after(name, function(view)
                local state = states[view]
                if state then guardedRefresh(state, false) end
            end)
        end
        for _, name in ipairs({ "onClose", "onDestroyView", "_onBeginLogout", "_onSceneClose" }) do
            local original = cls[name]
            if type(original) == "function" then
                cls[name] = function(view, ...)
                    close(view, true)
                    return original(view, ...)
                end
            end
        end
        return true
    end
    return api
end

return Controller
