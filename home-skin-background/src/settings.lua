local Settings = {}
local SPECS = {
    {kind="enabled", name="homeSkinBackground", field="_homeBackground", key="CodexHomeSkinBackgroundV1", default=0},
    {kind="source", name="homeBackgroundSource", field="_homeBackgroundSource", key="CodexHomeSkinBackgroundSourceV1", default=1},
    {kind="skinBrightness", name="homeSkinImageBrightness", field="_homeSkinImageBrightness", key="CodexHomeSkinImageBrightnessV1", default=100,
        values={50,75,100,125,150,175,200}, defaultIndex=2},
    {kind="brightness", name="homeSceneBrightness", field="_homeBackgroundBrightness", key="CodexHomeSceneBrightnessV1", default=1},
}
local TEXT = {
    zh = {
        enabled={"主页皮肤背景", "使用当前皮肤的专属背景", {"关闭", "跟随皮肤"}},
        source={"主页背景来源", "切换背景图片，保留当前动态人物", {"立绘背景", "L2D 背景"}},
        skinBrightness={"皮肤背景亮度", "单独调整皮肤背景图片；100% 为原亮度，选择后立即生效", {"50%", "75%", "100%（原亮度）", "125%", "150%", "175%", "200%"}},
        brightness={"原场景亮度", "仅调整原房间和幕布；皮肤背景亮度由上方选项控制", {"原亮", "柔暗", "更暗", "关闭（亮度 0）"}},
    },
    tw = {
        enabled={"主頁造型背景", "使用目前造型的專屬背景", {"關閉", "跟隨造型"}},
        source={"主頁背景來源", "切換背景圖片，保留目前動態人物", {"立繪背景", "L2D 背景"}},
        skinBrightness={"造型背景亮度", "獨立調整造型背景圖片；100% 為原亮度，選擇後立即生效", {"50%", "75%", "100%（原亮度）", "125%", "150%", "175%", "200%"}},
        brightness={"原場景亮度", "僅調整原房間和幕布；造型背景亮度由上方選項控制", {"原亮", "柔暗", "更暗", "關閉（亮度 0）"}},
    },
    en = {
        enabled={"Home skin background", "Use the selected skin's background.", {"Off", "Follow skin"}},
        source={"Home background source", "Change the background and keep the animated character.", {"Illustration", "L2D background"}},
        skinBrightness={"Skin background brightness", "Adjust the skin image separately. Changes apply immediately.", {"50%", "75%", "100% (original)", "125%", "150%", "175%", "200%"}},
        brightness={"Room / curtain brightness", "Adjust the original room and curtains independently of the skin image.", {"Original", "Dim", "Darker", "Off (brightness 0)"}},
    },
}

local function labels(row, drop, switch)
    local result = {}
    local function collect(kind)
        local ok, all = pcall(function() return row:GetComponentsInChildren(typeof(kind), true) end)
        if not ok or not all then return end
        for index = 0, all.Length - 1 do
            local label = all[index]
            if label and not label.transform:IsChildOf(drop.gameObject.transform)
                and (not switch or not label.transform:IsChildOf(switch.transform)) then
                local okLang, language = pcall(function()
                    return label.gameObject:GetComponent(typeof(SLFramework.LangTxt))
                end)
                if okLang and language then UnityEngine.Object.Destroy(language) end
                table.insert(result, label)
            end
        end
    end
    if TMPro and TMPro.TMP_Text then collect(TMPro.TMP_Text) end
    if #result == 0 and UnityEngine.UI.Text then collect(UnityEngine.UI.Text) end
    if #result == 0 then error("home background settings labels unavailable") end
    return result
end

local function value(spec)
    local home = rawget(_G, "HomeSkinBackgroundPrototype")
    if spec.values then
        local result = home and home.getSkinBrightness() or PlayerPrefsHelper.getNumber(spec.key, spec.default)
        for index, percent in ipairs(spec.values) do if percent == result then return index-1 end end
        return spec.defaultIndex
    end
    if home then
        if spec.kind == "enabled" then return home.isEnabled() and 1 or 0 end
        if spec.kind == "source" then return home.getSource() == "illustration" and 0 or 1 end
        return home.getBrightness()
    end
    local result = PlayerPrefsHelper.getNumber(spec.key, spec.default)
    local max = spec.kind == "brightness" and 3 or 1
    return (result == math.floor(result) and result >= 0 and result <= max) and result or spec.default
end

local function changed(state, index)
    local max = state.spec.values and #state.spec.values-1 or (state.spec.kind == "brightness" and 3 or 1)
    if state.updating or type(index) ~= "number" or index ~= math.floor(index) or index < 0 or index > max then return end
    local home = rawget(_G, "HomeSkinBackgroundPrototype")
    local stored = state.spec.values and state.spec.values[index+1] or index
    if home then
        if state.spec.kind == "enabled" then home.setEnabled(index == 1)
        elseif state.spec.kind == "source" then home.setSource(index == 0 and "illustration" or "l2d")
        elseif state.spec.kind == "skinBrightness" then home.setSkinBrightness(stored)
        else home.setBrightness(index) end
    else
        PlayerPrefsHelper.setNumber(state.spec.key, stored)
        if PlayerPrefsHelper.flush then PlayerPrefsHelper.flush() end
        PlayerPrefsHelper.save()
    end
end

local function refresh(view)
    local ok, language = pcall(function() return GameConfig:GetCurLangShortcut() end)
    local text = (ok and TEXT[language]) or TEXT.en
    for _, state in ipairs(view._homeBackgroundRows or {}) do
        local words = text[state.spec.kind]
        for index = 1, 2 do
            if state.labels[index] then state.labels[index].text = words[index] end
        end
        state.updating = true
        state.drop:ClearOptions()
        state.drop:AddOptions(words[3])
        if state.template then recthelper.setHeight(state.template.transform, 42 + #words[3]*52) end
        state.drop:SetValue(value(state.spec))
        state.updating = false
    end
end

local function init(view)
    local original = gohelper.findChild(view.viewGO, "graphicsScroll/Viewport/Content/videomode")
    if not original then error("video mode settings template unavailable") end
    local states = {}
    view._homeBackgroundRows = states
    for index = #SPECS, 1, -1 do
        local spec = SPECS[index]
        local row = gohelper.cloneInPlace(original, spec.name)
        local state = {spec=spec, row=row}
        table.insert(states, 1, state)
        local drop = gohelper.findChildDropdown(row, "dropvideoswitch")
        if not drop then error("settings template dropdown unavailable") end
        local switch = gohelper.findChild(row, "switch")
        state.drop, state.labels = drop, labels(row, drop, switch)
        state.template = gohelper.findChild(row, "dropvideoswitch/Template")
        view[spec.field .. "Row"], view[spec.field .. "Drop"] = row, drop
        view[spec.field .. "Labels"], view[spec.field .. "Template"] = state.labels, state.template
        if switch then gohelper.setActive(switch, false) end
        row.transform:SetAsFirstSibling()
        gohelper.setActive(row, true)
    end
    refresh(view)
end

local function guarded(view, callback)
    local ok, reason = pcall(callback, view)
    if ok then return end
    for _, state in ipairs(view._homeBackgroundRows or {}) do
        if state.drop and state.listening then pcall(state.drop.RemoveOnValueChanged, state.drop) end
        pcall(gohelper.destroy, state.row)
        local prefix = state.spec.field
        view[prefix.."Row"], view[prefix.."Drop"], view[prefix.."Labels"], view[prefix.."Template"] = nil,nil,nil,nil
    end
    view._homeBackgroundRows = nil
    if logError then logError("[HomeSkinBackground] settings unavailable: " .. tostring(reason)) end
end

function Settings.install(cls)
    if rawget(cls, "_homeBackgroundSettingsInstalled") then return end
    cls._homeBackgroundSettingsInstalled = true
    local initView, add, remove, open = cls.onInitView, cls.addEvents, cls.removeEvents, cls.onOpen
    local languageChanged = cls._onChangeLangTxt
    function cls:onInitView(...)
        local result = initView(self, ...)
        guarded(self, init)
        return result
    end
    function cls:addEvents(...)
        local result = add(self, ...)
        for _, state in ipairs(self._homeBackgroundRows or {}) do
            if not state.listening then state.drop:AddOnValueChanged(changed, state); state.listening=true end
        end
        return result
    end
    function cls:removeEvents(...)
        for _, state in ipairs(self._homeBackgroundRows or {}) do
            if state.listening then state.drop:RemoveOnValueChanged(); state.listening=false end
        end
        return remove(self, ...)
    end
    function cls:onOpen(...)
        local result = open(self, ...)
        guarded(self, refresh)
        return result
    end
    function cls:_onChangeLangTxt(...)
        local result
        if languageChanged then result = languageChanged(self, ...) end
        guarded(self, refresh)
        return result
    end
end

return Settings
