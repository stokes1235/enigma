local Controls = {}
local views = setmetatable({}, { __mode="k" })
local TEXT = {
    zh={ "背景：立绘", "背景：L2D", "（暂无）" },
    tw={ "背景：立繪", "背景：L2D", "（暫無）" },
    en={ "BG: Illustration", "BG: L2D", " (none)" },
}
local function alive(value) return value and not gohelper.isNil(value) end

local function clicked(state)
    state.api.setSource(state.api.getSource() == "l2d" and "illustration" or "l2d")
end

function Controls.dispose(view)
    local state = views[view]
    if not state then return end
    views[view] = nil
    if state.click then pcall(state.click.RemoveClickListener, state.click) end
    if alive(state.node) then gohelper.destroy(state.node) end
end

local function create(view, api)
    local sample = view._txtanacn or view._txtanaen
    if not sample or not sample.font then return end
    local state = {api=api}
    views[view] = state
    state.node = gohelper.create2d(view.viewGO, "homeBackgroundSourceButton")
    local transform = state.node.transform
    transform.anchorMin, transform.anchorMax, transform.pivot = Vector2(1,1), Vector2(1,1), Vector2(1,1)
    recthelper.setWidth(transform, 238)
    recthelper.setHeight(transform, 46)
    recthelper.setAnchorX(transform, -34)
    recthelper.setAnchorY(transform, -108)
    transform:SetAsLastSibling()
    local image = gohelper.onceAddComponent(state.node, gohelper.Type_Image)
    image.color, image.raycastTarget, image.maskable = Color.New(0.035,0.045,0.065,0.88), true, false
    local label = gohelper.create2d(state.node, "label")
    label.transform.anchorMin, label.transform.anchorMax, label.transform.pivot = Vector2(0.5,0.5), Vector2(0.5,0.5), Vector2(0.5,0.5)
    recthelper.setWidth(label.transform, 230)
    recthelper.setHeight(label.transform, 44)
    recthelper.setAnchorX(label.transform, 0)
    recthelper.setAnchorY(label.transform, 0)
    state.label = gohelper.onceAddComponent(label, gohelper.Type_TextMesh)
    state.label.font, state.label.fontSize = sample.font, 22
    state.label.enableAutoSizing, state.label.enableWordWrapping = false, false
    state.label.alignment = (TMPro.TextAlignmentOptions and TMPro.TextAlignmentOptions.Center) or 514
    state.label.color = Color.New(1,1,1,0.96)
    state.label.raycastTarget, state.label.maskable = false, false
    state.click = gohelper.getClick(state.node)
    state.click:AddClickListener(clicked, state)
    return state
end

function Controls.update(view, api, visible)
    local state = views[view]
    if not visible then
        if state and alive(state.node) then gohelper.setActive(state.node, false) end
        return
    end
    if state and not alive(state.node) then Controls.dispose(view); state=nil end
    state = state or create(view, api)
    if not state then return end
    state.api = api
    local ok, language = pcall(function() return GameConfig:GetCurLangShortcut() end)
    local words = (ok and TEXT[language]) or TEXT.en
    local source, background = api.backgroundFor(view._heroSkinConfig)
    local text = words[source == "illustration" and 1 or 2] .. (background and "" or words[3])
    if state.label.text ~= text then state.label.text = text end
    gohelper.setActive(state.node, true)
end

return Controls
