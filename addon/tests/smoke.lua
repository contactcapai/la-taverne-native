-- Run from rust-native: lua addon/tests/smoke.lua
-- Mock APIs only; no game or real player's data is accessed.
local handler, tasks, reloads = nil, {}, 0
local delays = {}
local combat, broken, noBags = false, false, false
CreateFrame = function()
    return {RegisterEvent=function() end, SetScript=function(_, _, fn) handler=fn end}
end
DEFAULT_CHAT_FRAME = {AddMessage=function() end}
SlashCmdList = {}
C_Timer = {After=function(delay, fn) tasks[#tasks+1]=fn; delays[#delays+1]=delay end}
local function flush()
    local pending = tasks; tasks = {}
    for _, fn in ipairs(pending) do fn() end
end
InCombatLockdown = function() return combat end
UnitFullName = function() return 'Élodie Test', 'Royaume' end
UnitGUID = function() return 'Player-1-ABC' end
GetBuildInfo = function() return '1.60.1', 'test', 'test', 16001 end
GetServerTime = function() return 1700000000 end
GetRealmName = function() return 'Royaume' end
UnitLevel = function() return 25 end
UnitRace = function() return 'Orc' end
UnitClass = function() return 'Démoniste', 'WARLOCK' end
UnitFactionGroup = function() return 'Horde' end
GetGuildInfo = function() return 'Les "amis" \\ du feu' end
GetInventoryItemID = function(_, slot) return slot == 16 and 123 or nil end
GetInventoryItemLink = function() return '|Hitem:123|h[Épée du test]|h' end
C_Container = {
    GetContainerNumSlots=function(bag) return bag == 0 and 2 or 0 end,
    GetContainerItemInfo=function(_, slot)
        if broken then error('simulated API error') end
        if slot == 1 and not noBags then return {itemID=456,hyperlink='|Hitem:456|h[Étoffe]|h',stackCount=7} end
    end,
}
GetProfessions = function() return 1, nil, 3, nil, 5 end
GetProfessionInfo = function(index) return 'Métier '..index, nil, 10, 75, nil, nil, index end
ReloadUI = function() reloads=reloads+1 end
assert(loadfile('addon/LaTaverne/LaTaverne.lua'))()
handler(nil, 'PLAYER_LOGIN'); flush()
assert(LaTaverneExport:find('Élodie Test', 1, true))
assert(LaTaverneExport:find('Métier 5', 1, true), 'nil profession slots must not hide secondary skills')
assert(LaTaverneExport:find('"count":7', 1, true))
assert(reloads == 0)
local valid = LaTaverneExport
combat = true
SlashCmdList.LATAVERNE('capture'); assert(reloads == 0 and LaTaverneExport == valid)
combat = false; broken = true
SlashCmdList.LATAVERNE('capture'); assert(reloads == 0 and LaTaverneExport == valid)
broken = false
SlashCmdList.LATAVERNE('capture'); assert(reloads == 1)
local f = assert(io.open('addon/tests/generated-snapshot.lua', 'wb'))
f:write('LaTaverneExport = ', string.format('%q', LaTaverneExport), '\n'); f:close()
noBags = true; handler(nil, 'BAG_UPDATE_DELAYED'); flush()
assert(LaTaverneExport:find('"bags":[]', 1, true), 'empty inventory must stay a JSON array')
GetProfessions = nil; C_Container = nil
handler(nil, 'PLAYER_LOGOUT')
assert(LaTaverneExport:find('API des sacs indisponible', 1, true))
assert(LaTaverneExport:find('API des metiers indisponible', 1, true))
assert(reloads == 1, 'automatic events must never reload UI')
for _=1,100 do handler(nil,'QUEST_LOG_UPDATE') end
assert(#tasks==1, 'event bursts must coalesce into one capture')
assert(delays[#delays]>=10, 'automatic capture must be throttled')
flush()
local oldInventory=GetInventoryItemID
GetInventoryItemID=function(_,slot)
    handler(nil,'QUEST_LOG_UPDATE') -- Simulate a synchronous event during a read.
    return oldInventory(_,slot)
end
SlashCmdList.LATAVERNE('capture')
assert(#tasks==0,'capture reads must not create a self-sustaining event loop')
GetInventoryItemID=oldInventory
print('PASS: Lua capture, Unicode, sparse professions, combat, failure preservation, empty bags, missing APIs, explicit reload.')
