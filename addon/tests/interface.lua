-- Run from rust-native with LuaJIT. Exercises interaction without launching WoW.
dofile('addon/tests/smoke.lua')
local frames = {}
local methods = {}
local function object()
    return setmetatable({scripts={}, shown=true}, {__index=methods})
end
for _, key in ipairs({'SetSize','SetPoint','SetClampedToScreen','SetMovable','EnableMouse',
    'RegisterForDrag','SetWidth','SetJustifyH','SetFrameStrata','SetFrameLevel',
    'RegisterForClicks','SetTexture','SetTexCoord','SetHighlightTexture','ClearAllPoints',
    'StartMoving','StopMovingOrSizing','RegisterEvent'}) do methods[key]=function() end end
function methods:SetText(text) self.text=text end
function methods:SetEnabled(value) self.enabled=value end
function methods:SetScript(key, fn) self.scripts[key]=fn end
function methods:HookScript(key, fn) self.scripts[key]=fn end
function methods:SetPoint(...) self.point={...}; self.positionCalls=(self.positionCalls or 0)+1 end
function methods:CreateFontString() return object() end
function methods:CreateTexture() return object() end
function methods:Hide() self.shown=false end
function methods:Show() self.shown=true end
function methods:IsShown() return self.shown end
function methods:GetWidth() return self.width or 140 end
function methods:GetHeight() return self.height or 140 end
function methods:GetFrameLevel() return 1 end
function methods:GetEffectiveScale() return 1 end
function methods:GetCenter() return 100,100 end
CreateFrame=function(_, name)
    local f=object(); f.TitleText=object(); frames[#frames+1]=f
    if name then _G[name]=f end
    return f
end
UIParent=object(); Minimap=object()
UISpecialFrames={}; tinsert=table.insert; date=os.date
GameTooltip={Hide=function() end}
GetCursorPosition=function() return 180,100 end
local now=10
GetTime=function() return now end
local fighting=false
InCombatLockdown=function() return fighting end
LaTaverneSettings={angle='invalid'}
local journalOpened=0
SlashCmdList.FOREVERDUNGEONJOURNAL=function() journalOpened=journalOpened+1 end
dofile('addon/LaTaverne/Interface.lua')
frames[1].scripts.OnEvent()
assert(LaTaverneSettings.angle==220)
assert(not LaTavernePanel:IsShown())
assert(frames[4].enabled)
frames[4].scripts.OnClick(); assert(journalOpened==1)
LaTaverneMinimapButton.scripts.OnClick()
assert(LaTavernePanel:IsShown())
SlashCmdList.LATAVERNE(''); assert(not LaTavernePanel:IsShown())
LaTaverneMinimapButton.scripts.OnDragStart(LaTaverneMinimapButton)
LaTaverneMinimapButton.scripts.OnUpdate()
assert(LaTaverneSettings.angle==0)
LaTaverneMinimapButton.scripts.OnDragStop(LaTaverneMinimapButton)
assert(not LaTaverneMinimapButton.scripts.OnUpdate)
assert(not LaTavernePanel:IsShown())
LaTaverneMinimapButton.scripts.OnClick()
assert(not LaTavernePanel:IsShown(), 'dropping the launcher must not open the panel')
now=11
LaTaverneMinimapButton.scripts.OnClick(); assert(LaTavernePanel:IsShown())
LaTaverneAPI.Toggle()
local old=LaTaverneMinimapButton.positionCalls
Minimap.width=200; Minimap.scripts.OnSizeChanged()
assert(LaTaverneMinimapButton.positionCalls==old+1 and LaTaverneMinimapButton.point[4]==110)
GetMinimapShape=function()return 'SQUARE'end
LaTaverneSettings.angle=45; Minimap.scripts.OnSizeChanged()
assert(math.abs(LaTaverneMinimapButton.point[4]-110)<0.01)
SlashCmdList.LATAVERNE('reset'); assert(LaTaverneSettings.angle==220 and LaTavernePanel:IsShown())
LaTaverneAPI.Toggle()
local button=frames[3]
fighting=true; apiReloaded=false
ReloadUI=function() apiReloaded=true end
LaTaverneAPI.Toggle(); assert(button.enabled==false)
button.scripts.OnClick(); assert(not apiReloaded)
fighting=false; LaTavernePanel.scripts.OnUpdate(nil, 1)
assert(button.enabled==true)
button.scripts.OnClick(); assert(apiReloaded)
assert(UISpecialFrames[1]=='LaTavernePanel')
-- /taverne releve opens our own panel to offer the reload (never a Blizzard popup).
LaTavernePanel:Hide(); apiReloaded=false
SlashCmdList.LATAVERNE('releve')
assert(LaTavernePanel:IsShown() and not apiReloaded, 'releve shows the panel, the reload stays a click')
assert(rawget(_G, 'StaticPopupDialogs') == nil)
print('PASS: panel toggle, slash command, drag, settings migration, combat guard, explicit export.')
