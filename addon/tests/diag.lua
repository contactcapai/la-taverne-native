-- Run from rust-native: lua addon/tests/diag.lua
-- Mock APIs only. Exercises /taverne diag without launching WoW.
dofile('addon/tests/smoke.lua')
local timers, diagHandler, sent, sendFails, instance, fighting = {}, nil, 0, false, false, false
C_Timer = {After=function(_, fn) timers[#timers+1]=fn end}
local function flush()
    local pending = timers; timers = {}
    for _, fn in ipairs(pending) do fn() end
end
CreateFrame = function()
    return {RegisterEvent=function() end, SetScript=function(_, _, fn) diagHandler=fn end}
end
InCombatLockdown = function() return fighting end
IsInInstance = function() return instance end
UnitName = function() return 'Élodie Test' end
WOW_PROJECT_ID = 18
C_ChatInfo = {
    RegisterAddonMessagePrefix=function() return true end,
    SendAddonMessage=function(prefix, text, channel)
        if sendFails then error('blocked') end
        assert(prefix == 'LaTaverne' and text == 'diag' and channel == 'WHISPER', 'one whisper to ourselves only')
        sent = sent + 1
        return 0
    end,
}
local installed = {{'Questie', true}, {'Élan du test', true}, {'Auctionator', false}, {'ForeverDungeonJournal', true}}
C_AddOns = {
    GetNumAddOns=function() return #installed end,
    GetAddOnInfo=function(i) return installed[i][1] end,
    IsAddOnLoaded=function(i) return installed[i][2] end,
}

-- Combat: nothing is probed.
fighting = true
SlashCmdList.LATAVERNE('diag')
assert(LaTaverneAPI.diag == nil and sent == 0)
fighting = false

-- Open world, message echoed back.
SlashCmdList.LATAVERNE(' Diag ')
local d = LaTaverneAPI.diag
assert(d and d.comm == 'pending' and sent == 1 and d.commResult == '0')
assert(d.build == '1.60.1' and d.interface == 16001 and d.projectId == 18)
assert(d.apis['C_ChatInfo.SendAddonMessage'] == true)
assert(d.apis['C_Container.GetContainerItemInfo'] == false, 'smoke.lua removed C_Container')
assert(d.apis['GetItemInfo'] == false)
assert(#d.addons == 2 and d.addons[1] == 'Questie' and d.addons[2] == 'ForeverDungeonJournal',
    'only loaded addons with plain names are listed')
diagHandler(nil, 'CHAT_MSG_ADDON', 'Autre', 'diag'); assert(d.comm == 'pending')
diagHandler(nil, 'CHAT_MSG_ADDON', 'LaTaverne', 'diag'); assert(d.comm == 'ok')
flush(); assert(d.comm == 'ok', 'the timeout must not downgrade a received echo')

-- The diagnostic travels with the next explicit capture.
SlashCmdList.LATAVERNE('capture')
assert(LaTaverneExport:find('"diag":{', 1, true))
assert(LaTaverneExport:find('"comm":"ok"', 1, true))
assert(LaTaverneExport:find('"addons":["Questie","ForeverDungeonJournal"]', 1, true))
assert(LaTaverneExport:find('"sources":{}', 1, true), 'no third-party source without third-party data')
local f = assert(io.open('addon/tests/generated-diag-snapshot.lua', 'wb'))
f:write('LaTaverneExport = ', string.format('%q', LaTaverneExport), '\n'); f:close()

-- No echo within the delay.
SlashCmdList.LATAVERNE('diag'); d = LaTaverneAPI.diag
assert(d.comm == 'pending'); flush(); assert(d.comm == 'no-echo')
diagHandler(nil, 'CHAT_MSG_ADDON', 'LaTaverne', 'diag'); assert(d.comm == 'no-echo')

-- Instance: no message is sent at all.
instance = true; local before = sent
SlashCmdList.LATAVERNE('diag'); d = LaTaverneAPI.diag
assert(d.comm == 'instance' and sent == before); flush(); assert(d.comm == 'instance')
instance = false

-- The client refuses the call.
sendFails = true
SlashCmdList.LATAVERNE('diag'); d = LaTaverneAPI.diag
assert(d.comm == 'refused' and d.commResult == 'error'); flush(); assert(d.comm == 'refused')
sendFails = false

-- No messaging API, no addon listing API.
C_ChatInfo = nil; C_AddOns = nil
SlashCmdList.LATAVERNE('diag'); d = LaTaverneAPI.diag
assert(d.comm == 'no-api' and #d.addons == 0)
assert(d.apis['C_ChatInfo.SendAddonMessage'] == false)
print('PASS: diag in combat, echo, timeout, instance, refusal, missing APIs, export with capture.')
