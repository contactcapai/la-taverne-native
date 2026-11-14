-- Original La Taverne addon. No external code, network or gameplay automation.
-- Only a JSON string is saved; the desktop client never executes Lua.
local frame = CreateFrame("Frame")
local ready, pending, collecting = false, false, false
local lastAutomatic = -10
LaTaverneAPI = {}
local arrayMT = {}
local function array() return setmetatable({}, arrayMT) end
local function quote(value)
    return '"' .. tostring(value):gsub('[%z\1-\31\\"]', function(c)
        if c == '"' then return '\\"' end
        if c == '\\' then return '\\\\' end
        return string.format('\\u%04x', string.byte(c))
    end) .. '"'
end
local function json(value)
    local kind = type(value)
    if kind == "string" then return quote(value) end
    if kind == "number" then return tostring(value) end
    if kind == "boolean" then return value and "true" or "false" end
    if kind ~= "table" then return "null" end
    local out = {}
    if getmetatable(value) == arrayMT then
        for _, v in ipairs(value) do out[#out + 1] = json(v) end
        return '[' .. table.concat(out, ',') .. ']'
    end
    for k, v in pairs(value) do out[#out + 1] = quote(k) .. ':' .. json(v) end
    table.sort(out)
    return '{' .. table.concat(out, ',') .. '}'
end
local function message(text)
    DEFAULT_CHAT_FRAME:AddMessage("|cffdab265La Taverne :|r " .. text)
end
local function item(id, link, slot, count)
    local name = link and link:match('%[(.-)%]')
    return { id = id, name = name or ("Objet " .. tostring(id)), slot = slot, count = count or 1 }
end
local function capture()
    if not ready or (InCombatLockdown and InCombatLockdown()) then return false end
    local name, realm = UnitFullName("player")
    local guid = UnitGUID("player")
    if not name or not guid then return false end
    local _, _, _, interface = GetBuildInfo()
    local s = {
        schemaVersion = 1, addonVersion = "0.5.3", capturedAt = GetServerTime(),
        interface = interface, guid = guid, name = name, realm = realm or GetRealmName(),
        level = UnitLevel("player"), race = UnitRace("player"),
        className = UnitClass("player"), faction = UnitFactionGroup("player") or "",
        guild = GetGuildInfo("player") or "", equipment = array(), bags = array(),
        professions = array(), warnings = array(), sources = {},
    }
    for slot = 1, 19 do
        local id = GetInventoryItemID("player", slot)
        if id then
            s.equipment[#s.equipment + 1] = item(id, GetInventoryItemLink("player", slot), slot, 1)
        end
    end
    if C_Container and C_Container.GetContainerNumSlots and C_Container.GetContainerItemInfo then
        local lastBag = NUM_TOTAL_EQUIPPED_BAG_SLOTS or NUM_BAG_SLOTS or 4
        for bag = 0, math.min(lastBag, 5) do
            for slot = 1, C_Container.GetContainerNumSlots(bag) do
                local info = C_Container.GetContainerItemInfo(bag, slot)
                if info and info.itemID then
                    local entry = item(info.itemID, info.hyperlink, slot, info.stackCount)
                    entry.bag = bag
                    s.bags[#s.bags + 1] = entry
                end
            end
        end
    else
        s.warnings[#s.warnings + 1] = "API des sacs indisponible sur ce client."
    end
    if GetProfessions and GetProfessionInfo then
        local indices = { GetProfessions() }
        -- Slots can be nil (e.g. no second profession); ipairs would lose secondary skills.
        for i = 1, 6 do
            if indices[i] then
                local skillName, _, rank, maxRank, _, _, skillID = GetProfessionInfo(indices[i])
                if skillName then
                    s.professions[#s.professions + 1] = { name = skillName, rank = rank or 0,
                        maxRank = maxRank or 0, id = skillID or 0 }
                end
            end
        end
    else
        s.warnings[#s.warnings + 1] = "API des metiers indisponible sur ce client."
    end
    if LaTaverneAPI.Dungeons then
        local ok, dungeons = pcall(LaTaverneAPI.Dungeons, array)
        if ok then
            s.dungeons = dungeons
            -- Credit: these rows are read from the player's installed addon, never bundled.
            if #dungeons > 0 then s.sources.dungeons = "ForeverDungeonJournal" end
        else
            LaTaverneAPI.journalState = "error"
            s.warnings[#s.warnings + 1] = "Dungeon Journal : passerelle indisponible."
        end
    end
    if LaTaverneAPI.journalState == "partial" then
        s.warnings[#s.warnings + 1] = "Dungeon Journal : catalogue partiel pour respecter la limite du relevé."
    end
    if LaTaverneAPI.Economy then
        local ok, economy = pcall(LaTaverneAPI.Economy, array, s.bags)
        if ok then s.economy = economy
        else s.warnings[#s.warnings + 1] = "Atelier : relevé indisponible, ouvrez le métier puis réessayez." end
    end
    if LaTaverneAPI.diag then s.diag = LaTaverneAPI.diag end
    local payload = json(s)
    -- Reserve room for the saved-variable wrapper and the minimap setting.
    -- This is the escaped string size, not just the unescaped JSON size.
    if #quote(payload) > 1900000 and s.dungeons then
        s.dungeons = nil
        LaTaverneAPI.journalState = "error"
        s.warnings[#s.warnings + 1] = "Dungeon Journal trop volumineux : équipement, sacs et métiers conservés."
        payload = json(s)
    end
    if #quote(payload) > 1900000 then
        s.economy = nil
        s.warnings[#s.warnings + 1] = "Atelier trop volumineux : dernier relevé conservé dans l’application."
        payload = json(s)
    end
    if #quote(payload) > 1900000 then error("Export too large") end
    LaTaverneExport = payload
    LaTaverneAPI.snapshot = s
    return true
end
local function safeCapture()
    if collecting then return false end
    collecting = true
    local ok, result = pcall(capture)
    collecting = false
    if not ok then
        LaTaverneAPI.lastError = "Relevé impossible ; le dernier relevé est conservé."
        message(LaTaverneAPI.lastError)
        return false
    end
    if result then LaTaverneAPI.lastError = nil end
    return result
end
local function schedule()
    if pending or collecting then return end
    pending = true
    local now = GetTime and GetTime() or 0
    local delay = math.max(2, 10 - (now - lastAutomatic))
    C_Timer.After(delay, function()
        pending = false
        if safeCapture() then lastAutomatic = GetTime and GetTime() or 0 end
    end)
end
frame:RegisterEvent("PLAYER_LOGIN")
frame:RegisterEvent("PLAYER_LOGOUT")
frame:RegisterEvent("PLAYER_EQUIPMENT_CHANGED")
frame:RegisterEvent("BAG_UPDATE_DELAYED")
frame:RegisterEvent("SKILL_LINES_CHANGED")
frame:RegisterEvent("PLAYER_LEVEL_UP")
frame:RegisterEvent("QUEST_LOG_UPDATE")
frame:RegisterEvent("PLAYER_REGEN_ENABLED")
frame:SetScript("OnEvent", function(_, event)
    if event == "PLAYER_LOGIN" then ready = true; schedule()
    elseif event == "PLAYER_LOGOUT" then safeCapture()
    else schedule() end
end)
-- Diagnostic, on explicit request only: which APIs this client exposes, which addons are
-- active, and whether one addon message whispered to ourselves comes back. Read-only otherwise.
local DIAG_APIS = {
    "C_Container.GetContainerItemInfo", "C_TradeSkillUI.GetRecipeInfo", "C_TradeSkillUI.GetRecipeSchematic",
    "C_AuctionHouse.GetBrowseResults", "C_QuestLog.IsOnQuest", "C_QuestLog.GetNumQuestLogEntries",
    "C_QuestLog.GetInfo", "C_Item.GetItemInfo", "GetItemInfo", "GetProfessions", "GetMoney",
    "GetInventoryItemDurability", "GetSavedInstanceInfo", "UnitXP", "C_Map.GetBestMapForUnit",
    "C_ChatInfo.SendAddonMessage", "C_ChatInfo.RegisterAddonMessagePrefix", "C_AddOns.IsAddOnLoaded",
}
local function exists(path)
    local value = _G
    for part in path:gmatch("[^%.]+") do
        if type(value) ~= "table" then return false end
        value = value[part]
    end
    return value ~= nil
end
local diagFrame
function LaTaverneAPI.Diag()
    if InCombatLockdown and InCombatLockdown() then
        message("Attends la fin du combat pour lancer le diagnostic.")
        return false
    end
    local version, build, _, interface = GetBuildInfo()
    local d = { at = GetServerTime(), build = tostring(version or ""), buildNumber = tostring(build or ""),
        interface = tonumber(interface) or 0, projectId = tonumber(WOW_PROJECT_ID) or 0,
        apis = {}, addons = array(), comm = "no-api", commResult = "" }
    local present = 0
    for _, path in ipairs(DIAG_APIS) do
        local found = exists(path)
        d.apis[path] = found
        if found then present = present + 1 end
    end
    local addons = C_AddOns or {}
    local countOf = addons.GetNumAddOns or GetNumAddOns
    local nameOf = addons.GetAddOnInfo or GetAddOnInfo
    local loadedOf = addons.IsAddOnLoaded or IsAddOnLoaded
    if countOf and nameOf and loadedOf then
        local okCount, count = pcall(countOf)
        for i = 1, math.min(okCount and tonumber(count) or 0, 400) do
            local okName, name = pcall(nameOf, i)
            local okLoaded, loaded = pcall(loadedOf, i)
            -- Plain folder names only, so a cut can never split a multibyte character.
            if okName and okLoaded and loaded and type(name) == "string" and #name <= 60
                and not name:find("[^%w _%.!+%-]") and #d.addons < 100 then
                d.addons[#d.addons + 1] = name
            end
        end
    end
    local chat = C_ChatInfo
    if IsInInstance and IsInInstance() then
        d.comm = "instance"
    elseif chat and chat.SendAddonMessage and chat.RegisterAddonMessagePrefix and C_Timer and C_Timer.After then
        d.comm = "pending"
        if not diagFrame then
            diagFrame = CreateFrame("Frame")
            diagFrame:RegisterEvent("CHAT_MSG_ADDON")
            diagFrame:SetScript("OnEvent", function(_, _, prefix, text)
                pcall(function()
                    local current = LaTaverneAPI.diag
                    if prefix == "LaTaverne" and text == "diag" and current and current.comm == "pending" then
                        current.comm = "ok"
                        message("Diagnostic : message d'addon recu en retour.")
                    end
                end)
            end)
        end
        pcall(chat.RegisterAddonMessagePrefix, "LaTaverne")
        local okSend, result = pcall(chat.SendAddonMessage, "LaTaverne", "diag", "WHISPER", UnitName("player"))
        d.commResult = okSend and tostring(result) or "error"
        if not okSend then d.comm = "refused" end
        C_Timer.After(5, function()
            if LaTaverneAPI.diag == d and d.comm == "pending" then
                d.comm = "no-echo"
                message("Diagnostic : aucun message d'addon recu en retour.")
            end
        end)
    end
    LaTaverneAPI.diag = d
    message(string.format("Diagnostic : %d API sur %d, %d addons actifs. Attends 5 secondes, puis tape /taverne capture.",
        present, #DIAG_APIS, #d.addons))
    return true
end
SLASH_LATAVERNE1 = "/taverne"
function LaTaverneAPI.Export()
    if InCombatLockdown and InCombatLockdown() then
        message("Attends la fin du combat pour enregistrer le releve.")
        return false
    end
    if safeCapture() then ReloadUI(); return true end
    return false
end
SlashCmdList.LATAVERNE = function(command)
    if (command or ""):lower():match('^%s*capture%s*$') then
        LaTaverneAPI.Export() -- Explicit user action only.
    elseif (command or ""):lower():match('^%s*diag%s*$') then
        LaTaverneAPI.Diag() -- Explicit user action only.
    elseif (command or ""):lower():match('^%s*reset%s*$') and LaTaverneAPI.ResetUI then
        LaTaverneAPI.ResetUI()
    else
        if LaTaverneAPI.Toggle then LaTaverneAPI.Toggle()
        else message("/taverne capture : enregistrer le releve et recharger l'interface.") end
    end
end
