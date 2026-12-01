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
-- 0.6 sections: a Horde paladin-like character. character.logout() makes every API answer empty.
local character, factionsCollapsed = {}, false
function character.on()
    GetMoney = function() return 123456 end
    UnitXP = function() return 1500 end; UnitXPMax = function() return 8800 end
    GetXPExhaustion = function() return 300 end
    C_Map = {GetBestMapForUnit = function() return 1411 end,
        GetPlayerMapPosition = function() return {GetXY = function() return 0.51234, 0.43216 end} end}
    GetZoneText = function() return 'Durotar' end; GetSubZoneText = function() return 'Vallée des Épreuves' end
    GetInventoryItemDurability = function() return 40, 55 end
    GetNumSkillLines = function() return 4 end
    GetSkillLineInfo = function(i)
        local l = ({{'Métiers', true}, {'Forge', false, 150, 225, true}, {'Armes', true}, {'Défense', false, 120, 125, false}})[i]
        return l[1], l[2], false, l[3], 0, 2, l[4], l[5]
    end
    FACTION_STANDING_LABEL4, FACTION_STANDING_LABEL5 = 'Neutre', 'Amical'
    local factions = {{'Horde'}, {'Orgrimmar', 5, 3000, 9000, factionsCollapsed and 5000 or 4500, 76},
        {'Forever', header = true, collapsed = factionsCollapsed}, {'Durotar Supply and Logistics', 4, 0, 3000, 1200, 2587}}
    if factionsCollapsed then factions[4] = nil end
    GetNumFactions = function() return #factions end
    GetFactionInfo = function(i)
        local f = factions[i]
        if not f[2] then return f[1], '', 0, 0, 0, 0, false, false, true, f.collapsed or false, false, false, false, nil end
        return f[1], '', f[2], f[3], f[4], f[5], false, true, false, false, true, false, true, f[6]
    end
    GetQuestsCompleted = function(t) t = t or {}; t[100] = true; t[101] = true; t[7] = true; return t end
    GetNumQuestLogEntries = function() return 2, 1 end
    GetQuestLogTitle = function(i)
        if i == 1 then return 'Durotar', 0, nil, true, false, nil, nil, 0 end
        return 'Commission d’artisan : test', 20, nil, false, false, nil, nil, 5001
    end
    GetNumQuestLeaderBoards = function() return 1 end
    GetQuestLogLeaderBoard = function() return 'Barre de cuivre : 3/5', 'item', false end
    GetNumTalentTabs = function() return 3 end
    GetTalentTabInfo = function(tab) return ({'Sacré', 'Protection', 'Vindicte'})[tab], 'icon', tab == 2 and 11 or 0, 'file' end
    GetNumTalents = function() return 2 end
    GetTalentInfo = function(tab, i) return 'Talent '..tab..'-'..i, 'icon', i, 1, (tab == 2 and i == 1) and 5 or 0, 5 end
    GetNumSpellTabs = function() return 1 end
    GetSpellTabInfo = function() return 'Général', 'icon', 0, 3 end
    GetSpellBookItemInfo = function(i) if i == 3 then return 'FUTURESPELL', 999 end return 'SPELL', 100 + i end
    GetSpellBookItemName = function(i) return 'Sort '..i, 'Rang '..i end
    C_CurrencyInfo = {GetCurrencyListSize = function() return 2 end,
        GetCurrencyListInfo = function(i)
            if i == 1 then return {name = 'Divers', isHeader = true} end
            return {name = 'Faveur marchande', isHeader = false, quantity = 15, maxQuantity = 0}
        end,
        GetCurrencyListLink = function() return '|Hcurrency:3001|h[Faveur marchande]|h' end}
    UnitArmor = function() return 1500, 1650 end; UnitDefense = function() return 125, 10 end
    GetDodgeChance = function() return 5.123456 end; GetParryChance = function() return 5 end
    GetBlockChance = function() return 7.5 end; GetShieldBlock = function() return 30 end
    UnitStat = function(_, i) return 50 + i, 60 + i end; UnitHealthMax = function() return 1800 end
    -- Spec (dual spec at 40) and a raid lockout.
    C_SpecializationInfo = {GetActiveSpecGroup = function() return 1 end, GetNumSpecGroups = function() return 2 end,
        IsSpecSelectionEnabled = function() return true end, GetSpecialization = function() return 2 end,
        GetSpecializationInfo = function(i) return 900 + i, ({"Sacré", "Protection", "Vindicte"})[i] end}
    GetNumSavedInstances = function() return 2 end
    GetSavedInstanceInfo = function(i)
        if i == 1 then return "Repaire d’Onyxia", 77, 3600, 9, true, false, 0, true, 40, "40 joueurs", 1, 1 end
        return "Ancien verrou", 78, 0, 1, false, false, 0, false, 5, "Normal", 3, 3
    end
end
function character.logout()
    UnitXPMax = function() return 0 end
    C_Map = {GetBestMapForUnit = function() return nil end}
    GetNumSkillLines = function() return 0 end
    GetNumFactions = function() return 0 end
    GetQuestsCompleted = function() return {} end
    -- WoW Forever at logout (Groki, 1 Dec 2026): quest titles without level, objectives nor completion.
    GetQuestLogTitle = function(i)
        if i == 1 then return 'Durotar', 0, nil, true, false, nil, nil, 0 end
        return 'Commission d’artisan : test', 0, nil, false, false, nil, nil, 5001
    end
    GetNumQuestLeaderBoards = function() return 0 end
    GetTalentTabInfo = function() return 'Arbre', 'icon', 0, 'file' end
    GetTalentInfo = function() return 'Talent', 'icon', 1, 1, 0, 5 end
    GetNumSpellTabs = function() return 0 end
    C_CurrencyInfo = {GetCurrencyListSize = function() return 0 end, GetCurrencyListInfo = function() end}
    UnitArmor = function() return 0, 0 end
    GetMoney = function() return 0 end -- WoW Forever answers 0 at logout.
    GetNumSavedInstances = function() return 0 end
end
character.on()
-- Blizzard's globals are never written by the addon: a written global is tainted, and the game then
-- blocks Blizzard's own protected actions in the addon's name. Every global the addon's files create
-- during the whole test must be its own.
local ownGlobals = {LaTaverneAPI = true, LaTaverneExport = true, LaTaverneSettings = true, SLASH_LATAVERNE1 = true}
setmetatable(_G, {__newindex = function(t, key, value)
    local source = debug.getinfo(2, 'S').source
    if source:find('addon/LaTaverne/', 1, true) then
        assert(ownGlobals[key] or tostring(key):match('^LaTaverne'), 'the addon writes a global that is not its own: ' .. tostring(key))
    end
    rawset(t, key, value)
end})
local function loadAddon()
    assert(loadfile('addon/LaTaverne/LaTaverne.lua'))()
    assert(loadfile('addon/LaTaverne/Sections.lua'))()
end
loadAddon()
handler(nil, 'PLAYER_LOGIN'); flush()
assert(LaTaverneExport:find('Élodie Test', 1, true))
assert(LaTaverneExport:find('Métier 5', 1, true), 'nil profession slots must not hide secondary skills')
assert(LaTaverneExport:find('"count":7', 1, true))
assert(reloads == 0)
assert(LaTaverneExport:find('"warnings":[]', 1, true), 'empty lists must stay JSON arrays')
assert(LaTaverneExport:find('"addonVersion":"0.7.0"', 1, true))
assert(LaTaverneExport:find('"classFile":"WARLOCK"', 1, true) and LaTaverneExport:find('"raceFile":', 1, true), 'language-independent class token')
assert(LaTaverneExport:find('Durotar Supply and Logistics', 1, true) and LaTaverneExport:find('Faveur marchande', 1, true))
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
assert(LaTaverneExport:find('"count":7', 1, true), 'an empty bag reading must not erase the last one')
assert(LaTaverneExport:find('dernier relevé conservé : sacs', 1, true), 'kept sections must be reported')
GetProfessions = nil; C_Container = nil; GetNumSkillLines = nil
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

-- Logout capture (report of 30/11/2026): inventory, bag and profession APIs answer empty at
-- PLAYER_LOGOUT. The export must keep the last good reading, field by field, across sessions.
local oldServerTime = GetServerTime
local now = 1700000000
GetServerTime = function() return now end
local session = {recipes = {}, prices = {}}
local function load(keepExport)
    if not keepExport then LaTaverneExport = nil end
    tasks = {}
    loadAddon()
    -- Stand-in for Economy.lua: what this game session observed.
    LaTaverneAPI.Economy = function(array)
        local r = {recipes = array(), prices = array()}
        for _, x in ipairs(session.recipes) do r.recipes[#r.recipes + 1] = x end
        for _, x in ipairs(session.prices) do r.prices[#r.prices + 1] = x end
        return r
    end
    handler(nil, 'PLAYER_LOGIN') -- Callers flush() to keep the login capture, or drop it.
end
local function logoutOnly() tasks = {}; handler(nil, 'PLAYER_LOGOUT') end
local function recipe(id, name) return {id = id, name = name, profession = 'Couture', capturedAt = now,
    reagents = {}, complete = false, outputMin = 0, outputMax = 0, itemID = 0} end
local function price(id, copper, at) return {id = id, name = 'Objet '..id, copper = copper, source = 'Test',
    capturedAt = at, market = 'Royaume / Horde'} end
local function fullGame()
    GetInventoryItemID = function(_, slot) return slot <= 17 and 1000 + slot or nil end
    C_Container = {GetContainerNumSlots = function(bag) return bag <= 1 and 23 or 0 end,
        GetContainerItemInfo = function(bag, slot)
            if bag == 1 and slot == 23 then
                return {itemID = 3123, hyperlink = '|Hitem:3123:0:0:0|h[Commission d’artisan : test]|h', stackCount = 1}
            end
            return {itemID = 2000 + bag * 100 + slot, hyperlink = '|Hitem:1|h[Objet « '..slot..' »]|h', stackCount = 1}
        end}
    GetProfessions = function() return 1, 2, 3, 4, 5 end
    character.on()
end
local function loggingOut()
    GetInventoryItemID = function() return nil end
    C_Container = {GetContainerNumSlots = function() return 0 end, GetContainerItemInfo = function() end}
    GetProfessions = function() end
    character.logout()
end
local function counts(s)
    return #s.equipment, #s.bags, #s.professions, #s.economy.recipes, #s.economy.prices
end
local function byID(list) local m = {}; for _, x in ipairs(list) do m[x.id] = x end; return m end

-- Session 1: good reading in game.
fullGame()
session.recipes = {recipe(10, 'Recette 10'), recipe(11, 'Recette 11')}
session.prices = {price(456, 100, now), price(457, 200, now)}
load(false); flush()
local e, b, p, r, pr = counts(LaTaverneAPI.snapshot)
assert(e == 17 and b == 46 and p == 5 and r == 2 and pr == 2, 'full reading')
assert(LaTaverneAPI.snapshot.fieldCapturedAt.bags == now)
-- 0.6 sections, all read in game. The bank is read when it opens.
handler(nil, 'BANKFRAME_OPENED'); flush()
local s = LaTaverneAPI.snapshot
assert(#s.warnings == 0, 'complete client: no warning')
assert(s.money == 123456 and s.xp.max == 8800 and s.xp.rested == 300)
assert(s.position.uiMapID == 1411 and s.position.x == 51.23 and s.position.y == 43.22 and s.position.zone == 'Durotar')
assert(s.equipment[1].durability == 40 and s.equipment[1].durabilityMax == 55 and s.equipment[1].itemString == 'item:123')
assert(#s.skills == 2 and s.skills[1].name == 'Forge' and s.skills[1].category == 'Métiers' and s.skills[2].bonus == 2)
local reps = byID(s.reputations)
assert(#s.reputations == 2 and reps[76].value == 4500 and reps[2587].standing == 4 and reps[2587].standingLabel == 'Neutre')
assert(#s.questsCompleted == 3 and s.questsCompleted[1] == 7 and s.questsCompleted[3] == 101, 'sorted completed quests')
assert(#s.questLog == 1 and s.questLog[1].id == 5001 and s.questLog[1].zone == 'Durotar')
assert(s.questLog[1].objectives[1].text == 'Barre de cuivre : 3/5' and s.questLog[1].objectives[1].done == false)
assert(#s.talents == 3 and s.talents[2].points == 11 and #s.talents[2].talents == 1 and s.talents[2].talents[1].rank == 5)
assert(#s.spells == 2 and s.spells[2].id == 102 and s.spells[2].rank == 'Rang 2', 'future spells excluded')
assert(#s.currencies == 1 and s.currencies[1].id == 3001 and s.currencies[1].quantity == 15)
assert(s.stats.dodge == 5.12 and s.stats.defense == 135 and s.stats.stamina == 63 and s.stats.armor == 1650)
assert(#s.bank == 23 and s.bank[1].bag == -1, 'bank read while open')
assert(#s.writs == 1 and s.writs[1].id == 3123 and s.writs[1].inQuestLog == true, 'writ in bags and quest log')
-- Writs by the start of their name; a word merely containing "writ" is not one.
local isWrit = LaTaverneAPI.Sections.IsWrit
assert(isWrit("Commission d’artisan : test") and isWrit("Craftsman's Writ - Dense Weightstone") and isWrit("Writ of Safe Passage"))
assert(not isWrit("Writhing Haunt Bracers") and not isWrit("Bottes de la commission") and not isWrit(nil))
-- Same session, logout: everything answers empty.
now = now + 300
loggingOut()
handler(nil, 'PLAYER_LOGOUT')
e, b, p = counts(LaTaverneAPI.snapshot)
assert(e == 17 and b == 46 and p == 5, 'logout must not erase equipment, bags or professions')
s = LaTaverneAPI.snapshot
assert(s.money == 123456 and s.fieldCapturedAt.money == now - 300, 'money read as 0 at logout keeps the session value')
assert(s.questLog[1].level == 20 and s.questLog[1].objectives[1].text == 'Barre de cuivre : 3/5',
    'quest log degraded at logout keeps the session reading')
assert(s.xp.max == 8800 and s.position.x == 51.23 and s.stats.armor == 1650, 'values kept when unreadable')
assert(#s.reputations == 2 and #s.questsCompleted == 3 and #s.questLog == 1 and #s.spells == 2 and #s.currencies == 1)
assert(s.talents[2].points == 11, 'zero-point talent tabs at logout must not erase talents')
assert(#s.skills == 2 and #s.bank == 23 and #s.writs == 1)
assert(LaTaverneExport:find('dernier relevé conservé : équipement, sacs, métiers, compétences, quêtes terminées, '
    .. 'talents, sorts, monnaies, réputations.', 1, true), 'one warning lists kept sections')
assert(not LaTaverneExport:find('banque', 1, true), 'keeping the bank is normal')
assert(LaTaverneAPI.snapshot.fieldCapturedAt.bags == now - 300, 'kept sections keep their own date')
assert(LaTaverneAPI.snapshot.capturedAt == now)
-- The saved string itself decodes back to the same reading (Unicode and escapes included).
local decoded = LaTaverneAPI.Decode(LaTaverneExport)
e, b, p, r, pr = counts(decoded)
assert(e == 17 and b == 46 and p == 5 and r == 2 and pr == 2, 'saved export keeps 17 / 46 / 5')
assert(decoded.bags[1].name:find('«', 1, true) and decoded.guild == 'Les "amis" \\ du feu')

-- Session 2 (new game session, only the saved string survives): no profession window opened,
-- auction house visited. Logout again with empty APIs.
now = now + 3600
session.recipes = {}
session.prices = {price(456, 150, now), price(999, 50, now), price(457, 1, now - 7200)}
load(true); logoutOnly()
s = LaTaverneAPI.snapshot
e, b, p, r, pr = counts(s)
assert(#s.bank == 23 and #s.reputations == 2 and s.talents[2].points == 11, '0.6 sections kept across reloads')
assert(s.fieldCapturedAt.bank == now - 3900 and s.reputations[1].capturedAt == now - 3900)
assert(e == 17 and b == 46 and p == 5, 'previous session reading kept across reloads')
assert(r == 2, 'recipes kept until a profession window is read again')
assert(pr == 3, 'prices are merged by id, not replaced')
local prices = byID(s.economy.prices)
assert(prices[456].copper == 150, 'most recent price wins')
assert(prices[457].copper == 200, 'an older observation never replaces a newer one')
assert(prices[999].copper == 50)
assert(s.fieldCapturedAt.prices == now and s.fieldCapturedAt.recipes == now - 3600)
assert(s.fieldCapturedAt.equipment == now - 3900)

-- Session 3: profession window read again; its reading replaces the old recipe, others stay.
now = now + 60
session.recipes = {recipe(10, 'Recette 10 relue'), recipe(12, 'Recette 12')}
session.prices = {}
fullGame()
load(true); flush()
s = LaTaverneAPI.snapshot
local recipes = byID(s.economy.recipes)
assert(#s.economy.recipes == 3 and recipes[10].name == 'Recette 10 relue' and recipes[11] and recipes[12])
assert(#s.economy.prices == 3 and s.fieldCapturedAt.prices == now - 60, 'prices kept without AH visit')
assert(not LaTaverneExport:find('dernier relevé conservé', 1, true), 'no warning when everything was read')

-- /taverne releve: reads everything, prints a summary, offers the reload without forcing it.
local chat, popups = {}, {}
DEFAULT_CHAT_FRAME = {AddMessage = function(_, text) chat[#chat + 1] = text end}
StaticPopup_Show = function() error('Blizzard popups are never used: they would be tainted') end
LaTaverneAPI.ShowPanel = function() popups[#popups + 1] = 'panel' end
-- A collapsed reputation category hides a faction: it is not expanded, its last value is kept.
now = now + 60; factionsCollapsed = true; character.on()
local before = reloads
SlashCmdList.LATAVERNE('relevé')
s = LaTaverneAPI.snapshot
reps = byID(s.reputations)
assert(reps[76].value == 5000 and reps[2587].value == 1200 and reps[2587].capturedAt < reps[76].capturedAt)
assert(LaTaverneExport:find('Relevé partiel : réputations repliées non relues.', 1, true))
local summary = table.concat(chat, '\n')
assert(summary:find('17 objets portés, 46 en sacs, 23 en banque, 5 métiers, 3 recettes, 3 prix, 2 réputations, '
    .. '3 quêtes terminées, 1 quêtes en cours, 2 sorts, 1 monnaies, 1 commissions, 12 po 34 pa 56 pc', 1, true), summary)
assert(summary:find('réputations repliées', 1, true), 'warnings are shown with the summary')
assert(popups[1] == 'panel' and reloads == before, 'reload offered in our own panel, not forced')
assert(summary:find('Actualiser pour La Taverne', 1, true), 'the summary says how to write the file')
assert(rawget(_G, 'StaticPopupDialogs') == nil, 'Blizzard popup table left untouched')
SlashCmdList.LATAVERNE('releve'); assert(#popups == 2)
LaTaverneAPI.ShowPanel = nil
factionsCollapsed = false; character.on()
-- JSON cannot hold NaN: a broken value is dropped, the export stays readable.
GetDodgeChance = function() return 0 / 0 end
SlashCmdList.LATAVERNE('releve')
assert(LaTaverneAPI.snapshot.stats.dodge == nil and LaTaverneAPI.Decode(LaTaverneExport).stats.parry == 5)
-- An API that throws costs only its own section.
GetNumFactions = function() error('simulated') end
SlashCmdList.LATAVERNE('releve')
assert(#LaTaverneAPI.snapshot.reputations == 2 and LaTaverneExport:find('réputations illisibles', 1, true))
character.on()
-- An older client without these APIs: one warning names them, nothing breaks.
local saved = {GetMoney, GetNumTalentTabs, C_CurrencyInfo}
GetMoney, GetNumTalentTabs, C_CurrencyInfo = nil, nil, nil
SlashCmdList.LATAVERNE('releve')
assert(LaTaverneExport:find('API absentes sur ce client : argent, talents, monnaies.', 1, true))
assert(LaTaverneAPI.snapshot.money == 123456, 'missing API keeps the last value')
GetMoney, GetNumTalentTabs, C_CurrencyInfo = saved[1], saved[2], saved[3]
-- WoW Forever: no GetFactionInfo nor spell tabs, the modern C_Reputation and C_SpellBook tables.
local classic = {GetNumFactions, GetFactionInfo, GetNumSpellTabs, GetSpellTabInfo, GetSpellBookItemInfo}
GetNumFactions, GetFactionInfo, GetNumSpellTabs, GetSpellTabInfo, GetSpellBookItemInfo = nil, nil, nil, nil, nil
Enum = {SpellBookSpellBank = {Player = 0}, SpellBookItemType = {Spell = 1, FutureSpell = 2}}
local rows = {
    {name = 'Horde', isHeader = true, isHeaderWithRep = false, isCollapsed = false},
    {name = 'Orgrimmar', factionID = 76, reaction = 6, currentReactionThreshold = 9000, nextReactionThreshold = 21000, currentStanding = 12000},
    {name = 'Forever', isHeader = true, isHeaderWithRep = true, factionID = 2600, reaction = 4, currentReactionThreshold = 0,
        nextReactionThreshold = 3000, currentStanding = 10},
    {name = 'Durotar Supply and Logistics', factionID = 2587, reaction = 5, currentReactionThreshold = 3000,
        nextReactionThreshold = 9000, currentStanding = 4200},
}
C_Reputation = {GetNumFactions = function() return #rows end, GetFactionDataByIndex = function(i) return rows[i] end}
C_SpellBook = {GetNumSpellBookSkillLines = function() return 1 end,
    GetSpellBookSkillLineInfo = function() return {name = 'Général', itemIndexOffset = 0, numSpellBookItems = 3} end,
    GetSpellBookItemInfo = function(i) return {itemType = i == 3 and 2 or 1, spellID = 200 + i, name = 'Sort '..i, subName = 'Rang '..i} end}
now = now + 60
SlashCmdList.LATAVERNE('releve')
s = LaTaverneAPI.snapshot
reps = byID(s.reputations)
assert(reps[2587].standing == 5 and reps[2587].value == 4200 and reps[2587].max == 9000 and reps[2587].category == 'Forever',
    'DSL read through C_Reputation, under its own header')
assert(reps[2600] and reps[2600].category == 'Forever' and reps[76].category == 'Horde', 'a header with its own reputation names its category')
assert(#s.spells == 2 and s.spells[1].id == 201 and s.spells[2].rank == 'Rang 2', 'spells read through C_SpellBook, future ones left out')
assert(not LaTaverneExport:find('réputations, ', 1, true) and not LaTaverneExport:find('sorts.', 1, true), 'no missing API reported for them')
-- Forever talents: the talent tabs answer with no points, the tree is in C_Traits (spec columns = node groups).
local legacyTabs = {GetTalentTabInfo, GetTalentInfo}
GetTalentTabInfo = function(tab) return ({"Sacré", "Protection", "Vindicte"})[tab], "icon", 0, "file" end
GetTalentInfo = function() return "Talent", "icon", 1, 1, 0, 5 end
local nodes = {
    [11] = {ID = 11, posX = 100, posY = 100, ranksPurchased = 5, maxRanks = 5, groupIDs = {2}, entryIDs = {111}},
    [12] = {ID = 12, posX = 400, posY = 700, ranksPurchased = 1, maxRanks = 1, groupIDs = {2}, entryIDs = {112}},
    [13] = {ID = 13, posX = 100, posY = 100, ranksPurchased = 0, maxRanks = 3, groupIDs = {1}, entryIDs = {113}},
    [14] = {ID = 14, posX = 700, posY = 100, ranksPurchased = 2, maxRanks = 2, groupIDs = {1}, entryIDs = {114}, isVisible = false},
}
C_ClassTalents = {GetActiveConfigID = function() return 55 end}
C_SpecializationInfo.GetCombatConfigIDForSpecGroup = function() return 42 end
C_Traits = {GetConfigInfo = function(id) assert(id == 42, "the active spec group config first"); return {treeIDs = {7}} end,
    GetGroupDisplayInfoByTreeID = function() return {{groupID = 2, orderIndex = 2, displayName = "Protection"},
        {groupID = 1, orderIndex = 1, displayName = "Sacré"}} end,
    GetTreeNodes = function() return {11, 12, 13, 14} end,
    GetNodeInfo = function(_, id) return nodes[id] end,
    GetEntryInfo = function(_, e) return {definitionID = e} end,
    GetDefinitionInfo = function(d) return {spellID = d + 1000} end}
C_Spell = {GetSpellName = function(id) return "Sort " .. id end}
now = now + 60
SlashCmdList.LATAVERNE("releve")
s = LaTaverneAPI.snapshot
assert(#s.talents == 2 and s.talents[1].name == "Sacré" and s.talents[1].points == 0, "groups in display order, hidden node left out")
local prot = s.talents[2]
assert(prot.name == "Protection" and prot.points == 6 and #prot.talents == 2, "points summed per spec column")
assert(prot.talents[1].tier == 1 and prot.talents[1].column == 1 and prot.talents[1].rank == 5 and prot.talents[1].name == "Sort 1111",
    "talent position and name from its spell")
assert(prot.talents[2].tier == 2 and prot.talents[2].column == 2, "rows and columns from the node grid")
assert(s.spec.index == 2 and s.spec.name == "Protection" and s.spec.group == 1 and s.spec.groups == 2, "primary spec and dual spec")
assert(#s.lockouts == 1 and s.lockouts[1].name == "Repaire d’Onyxia" and s.lockouts[1].players == 40
    and s.lockouts[1].resetAt == now + 3600 and s.lockouts[1].raid == true, "running lockouts only, with their end date")
assert(not LaTaverneExport:find("talents.", 1, true), "talents no longer reported missing")
GetTalentTabInfo, GetTalentInfo = legacyTabs[1], legacyTabs[2]
C_Traits, C_ClassTalents, C_Spell = nil, nil, nil
C_SpecializationInfo.GetCombatConfigIDForSpecGroup = nil
-- At logout the lockouts answer empty: the running ones are kept.
loggingOut(); logoutOnly()
assert(#LaTaverneAPI.snapshot.lockouts == 1, "lockouts kept at logout")
character.on()
GetNumFactions, GetFactionInfo, GetNumSpellTabs, GetSpellTabInfo, GetSpellBookItemInfo = classic[1], classic[2], classic[3], classic[4], classic[5]
C_Reputation, C_SpellBook, Enum = nil, nil, nil
DEFAULT_CHAT_FRAME = {AddMessage = function() end}
print(('Export size with every section: %d bytes.'):format(#LaTaverneExport))

-- An export from another character is never merged.
local foreign = LaTaverneExport:gsub('Player%-1%-ABC', 'Player-9-XYZ')
LaTaverneExport = foreign
loggingOut(); load(true); logoutOnly()
assert(LaTaverneExport:find('"bags":[]', 1, true), 'empty inventory with nothing to keep stays a JSON array')
-- A corrupted saved string is ignored, not fatal.
LaTaverneExport = '{"guid":"Player-1-ABC",'
load(true); logoutOnly()
assert(LaTaverneExport:find('"equipment":[]', 1, true))

-- Classic 1.15 fallback when GetProfessions gives nothing: abandonable skill lines only.
GetNumSkillLines = function() return 5 end
GetSkillLineInfo = function(i)
    local lines = {{'Métiers', true}, {'Couture', false, 120, 150, true}, {'Armes', true},
        {'Épées', false, 50, 125, false}, {'Secourisme', false, 75, 150, true}}
    local l = lines[i]
    return l[1], l[2], false, l[3], 0, 0, l[4], l[5]
end
load(false); logoutOnly()
s = LaTaverneAPI.snapshot
assert(#s.professions == 2 and s.professions[1].name == 'Couture' and s.professions[2].rank == 75)
assert(not LaTaverneExport:find('API des metiers indisponible', 1, true))
GetNumSkillLines, GetSkillLineInfo = nil, nil

-- Hand over the same state as before these tests to the files that chain on this one.
character.on()
GetServerTime, C_Container, GetProfessions, GetInventoryItemID = oldServerTime, nil, nil, oldInventory
noBags = false
LaTaverneExport = nil
tasks = {}
loadAddon()
handler(nil, 'PLAYER_LOGIN'); flush()
print('PASS: Lua capture, Unicode, sparse professions, combat, failure preservation, empty bags, missing APIs, explicit reload, logout merge, price merge, kept recipes, Classic professions, 0.6 sections, bank, /taverne releve.')
