local preferences, rows = {}, {}
local language = "zh"
GameConfig={GetCurLangShortcut=function() return language end}
PlayerPrefsHelper={getNumber=function(key,default) return preferences[key] or default end,
    setNumber=function(key,value) preferences[key]=value end,flush=function() end,save=function() end}
function typeof(value) return value end
TMPro={TMP_Text="tmp"}; SLFramework={LangTxt="lang"}
UnityEngine={UI={Text="text"},Object={Destroy=function() end}}
recthelper={setHeight=function(transform,height) transform.height=height end}

local function label(text)
    return {text=text,transform={IsChildOf=function() return false end},
        gameObject={GetComponent=function() return nil end}}
end
local function makeRow(name)
    local row={name=name,transform={SetAsFirstSibling=function() end},template={transform={}},switch={transform={}}}
    row.labels={label("video title"),label("video description")}
    row.drop={gameObject={transform={}},options={}}
    function row.drop:ClearOptions() self.options={} end
    function row.drop:AddOptions(values) self.options=values end
    function row.drop:SetValue(value) self.value=value;if self.callback then self.callback(self.owner,value) end end
    function row.drop:AddOnValueChanged(callback,owner) self.callback,self.owner=callback,owner end
    function row.drop:RemoveOnValueChanged() self.callback,self.owner=nil,nil end
    function row:GetComponentsInChildren(kind)
        return kind=="tmp" and {Length=2,[0]=self.labels[1],[1]=self.labels[2]} or {Length=0}
    end
    return row
end
local original=makeRow("video mode")
gohelper={
    findChild=function(row,path)
        if path=="graphicsScroll/Viewport/Content/videomode" then return original end
        if path=="switch" then return row.switch end
        if path=="dropvideoswitch/Template" then return row.template end
    end,
    cloneInPlace=function(_,name) local row=makeRow(name);rows[#rows+1]=row;return row end,
    findChildDropdown=function(row) return row.drop end,
    setActive=function(object,value) object.active=value end,
    destroy=function(object) object.destroyed=true end,
}
local cls={onInitView=function(self) self.nativeInit=true end,addEvents=function() end,
    removeEvents=function() end,onOpen=function() end,_onChangeLangTxt=function() end}

function test_combined_graphics_settings(addon)
    addon.install(cls)
    local view=setmetatable({viewGO={}},{__index=cls})
    view:onInitView();view:addEvents()
    assert(view.nativeInit and #rows==5)
    local home=view._homeBackgroundDrop
    local ultimate=view._ultimateSkipDrop
    assert(home and ultimate and home~=ultimate)
    local source,brightness=view._homeBackgroundSourceDrop,view._homeBackgroundBrightnessDrop
    assert(source and brightness and source~=home and brightness~=home)
    assert(source.value==1 and brightness.value==1)
    local skinBrightness=view._homeSkinImageBrightnessDrop
    assert(skinBrightness and skinBrightness.value==2 and #skinBrightness.options==7)
    assert(view._homeSkinImageBrightnessLabels[1].text=='皮肤背景亮度')
    skinBrightness:SetValue(4)
    assert(preferences.CodexHomeSkinImageBrightnessV1==150)
    assert(home.value==0 and ultimate.value==0)
    assert(view._homeBackgroundLabels[1].text=="主页皮肤背景")
    assert(view._ultimateSkipLabels[1].text=="至终的仪式动画")
    assert(original.labels[1].text=="video title" and not original.destroyed)
    ultimate:SetValue(1);home:SetValue(1)
    assert(preferences.CodexUltimateSkipModeV1==2 and preferences.CodexHomeSkinBackgroundV1==1)
    source:SetValue(0);brightness:SetValue(2)
    assert(preferences.CodexHomeSkinBackgroundSourceV1==0 and preferences.CodexHomeSceneBrightnessV1==2)
    assert(#brightness.options==4 and brightness.options[4]=='关闭（亮度 0）')
    brightness:SetValue(3)
    assert(preferences.CodexHomeSceneBrightnessV1==3)
    source:SetValue(9);brightness:SetValue(-1)
    assert(preferences.CodexHomeSkinBackgroundSourceV1==0 and preferences.CodexHomeSceneBrightnessV1==3)
    home:SetValue(2)
    assert(preferences.CodexHomeSkinBackgroundV1==1)
    ultimate:SetValue(0)
    assert(preferences.CodexUltimateSkipModeV1==0 and preferences.CodexHomeSkinBackgroundV1==1)
    language="tw";view:_onChangeLangTxt()
    assert(view._homeBackgroundLabels[1].text=="主頁造型背景")
    language="jp";view:_onChangeLangTxt()
    assert(view._homeBackgroundLabels[1].text=="Home skin background")
    assert(home.value==1 and ultimate.value==0)
    assert(source.value==0 and brightness.value==3)
    assert(skinBrightness.value==4)
    view:removeEvents()
    assert(home.callback==nil and ultimate.callback==nil and source.callback==nil and brightness.callback==nil and skinBrightness.callback==nil)
end
