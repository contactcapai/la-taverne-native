-- Passive observations only: no AH query, purchase, filter change or craft.
local recipes, prices = {}, {}
local professionOpen, auctionOpen = false, false
local frame = CreateFrame("Frame")
local function safe(fn, ...)
    if type(fn) ~= "function" then return nil end
    local ok, a, b, c, d = pcall(fn, ...)
    if ok then return a, b, c, d end
end
local function idFromLink(link)
    return type(link) == "string" and tonumber(link:match("item:(%d+)")) or nil
end
local function validID(id) return type(id) == "number" and id > 0 and id < 1000000000 and id == math.floor(id) end
local function itemName(id, link)
    local name = type(link) == "string" and link:match("%[(.-)%]")
    -- Modern clients (WoW Forever) only expose the namespaced getter.
    if not name and C_Item then name = safe(C_Item.GetItemInfo, id) end
    if not name then name = safe(GetItemInfo, id) end
    return type(name) == "string" and name ~= "" and name or ("Objet " .. id)
end
local function market() return (GetRealmName() or "") .. " / " .. (UnitFactionGroup("player") or "") end
local function observePrice(id, copper, source, age)
    if not validID(id) or type(copper) ~= "number" or copper <= 0 or copper > 1000000000000 or copper ~= math.floor(copper) then return end
    local count = 0; for _ in pairs(prices) do count = count + 1 end
    if count >= 400 and not prices[id] then return end
    local at = GetServerTime() - math.floor((age or 0) * 86400)
    if prices[id] and prices[id].capturedAt > at then return end
    prices[id] = { id = id, copper = copper, source = source, capturedAt = at, market = market(), name = itemName(id) }
end
-- Skill-up colour: optimal = orange, medium = yellow, easy = green, trivial = grey.
local DIFFICULTY = { [0] = "optimal", [1] = "medium", [2] = "easy", [3] = "trivial",
    optimal = "optimal", medium = "medium", easy = "easy", trivial = "trivial" }
local function difficulty(info)
    local value = info.relativeDifficulty
    if value == nil then value = info.difficulty end
    if value == nil then value = info.type end
    return DIFFICULTY[value] or "unknown"
end
local function captureRecipes()
    if not professionOpen or not C_TradeSkillUI then return end
    -- Never change the player's filters. These are observed learned recipes, not a complete catalogue.
    if safe(C_TradeSkillUI.IsTradeSkillLinked) ~= false or safe(C_TradeSkillUI.IsTradeSkillGuild) then return end
    local ids = safe(C_TradeSkillUI.GetFilteredRecipeIDs)
    if type(ids) ~= "table" then return end
    local profession = safe(C_TradeSkillUI.GetTradeSkillDisplayName) or "Métier ouvert"
    for index, id in ipairs(ids) do
        if index > 500 then break end
        local info = safe(C_TradeSkillUI.GetRecipeInfo, id)
        if validID(id) and type(info) == "table" and info.learned == true then
            local r = { id = id, name = info.name or ("Recette " .. id), profession = profession,
                capturedAt = GetServerTime(), reagents = {}, complete = false, outputMin = 0, outputMax = 0, itemID = 0,
                difficulty = difficulty(info) }
            local schematic = safe(C_TradeSkillUI.GetRecipeSchematic, id, false)
            if type(schematic) == "table" and type(schematic.reagentSlotSchematics) == "table" then
                r.complete = true
                r.outputMin = schematic.quantityMin or 0; r.outputMax = schematic.quantityMax or r.outputMin
                r.itemID = schematic.outputItemID or 0
                for _, slot in ipairs(schematic.reagentSlotSchematics) do
                    if slot.required ~= false then
                        local options = slot.reagents
                        if type(options) == "table" and #options == 1 and validID(options[1].itemID) and (slot.quantityRequired or 0) > 0 then
                            r.reagents[#r.reagents + 1] = { id = options[1].itemID, name = itemName(options[1].itemID), quantity = slot.quantityRequired }
                        else r.complete = false end
                    end
                end
            elseif C_TradeSkillUI.GetRecipeNumReagents and C_TradeSkillUI.GetRecipeReagentInfo then
                local n = safe(C_TradeSkillUI.GetRecipeNumReagents, id)
                if type(n) == "number" and n <= 40 then
                    r.complete = true
                    for i = 1, n do
                        local name, _, quantity = safe(C_TradeSkillUI.GetRecipeReagentInfo, id, i)
                        local link = safe(C_TradeSkillUI.GetRecipeReagentItemLink, id, i)
                        local item = idFromLink(link)
                        if item and quantity and quantity > 0 then r.reagents[#r.reagents + 1] = {id=item,name=name or itemName(item,link),quantity=quantity}
                        else r.complete = false end
                    end
                    r.outputMin, r.outputMax = safe(C_TradeSkillUI.GetRecipeNumItemsProduced, id)
                    r.outputMin = r.outputMin or 0; r.outputMax = r.outputMax or r.outputMin
                end
            end
            r.itemID = idFromLink(safe(C_TradeSkillUI.GetRecipeItemLink, id)) or r.itemID
            if #r.reagents > 40 then r.reagents = {}; r.complete = false end
            if recipes[id] or LaTaverneAPI.recipeCount < 500 then
                if not recipes[id] then LaTaverneAPI.recipeCount = LaTaverneAPI.recipeCount + 1 end
                recipes[id] = r
            end
        end
    end
end
local function captureAuctions()
    if not auctionOpen or not C_AuctionHouse then return end
    local results = safe(C_AuctionHouse.GetBrowseResults)
    if type(results) ~= "table" then return end
    for i, row in ipairs(results) do
        if i > 400 then break end
        if type(row.itemKey) == "table" then observePrice(row.itemKey.itemID, row.minPrice, "AH : minimum affiché", 0) end
    end
end
LaTaverneAPI.recipeCount = 0
function LaTaverneAPI.Economy(array, bags)
    captureRecipes()
    local api = Auctionator and Auctionator.API and Auctionator.API.v1
    if api then
        local ids = {}; for _, item in ipairs(bags) do ids[item.id] = true end
        for _, recipe in pairs(recipes) do
            if recipe.itemID > 0 then ids[recipe.itemID] = true end
            for _, reagent in ipairs(recipe.reagents) do ids[reagent.id] = true end
        end
        local count = 0
        for id in pairs(ids) do
            count = count + 1; if count > 400 then break end
            local copper = safe(api.GetAuctionPriceByItemID, "LaTaverne", id)
            local age = safe(api.GetAuctionAgeByItemID, "LaTaverne", id)
            -- Unknown provider age must never look like a fresh quote.
            if type(age) == "number" and age >= 0 and age <= 365 then observePrice(id, copper, "Auctionator", age) end
        end
    end
    local result = { recipes = array(), prices = array() }
    for _, r in pairs(recipes) do
        local copy = {}; for k,v in pairs(r) do copy[k] = v end
        copy.reagents = array(); for _, reagent in ipairs(r.reagents) do copy.reagents[#copy.reagents+1] = reagent end
        result.recipes[#result.recipes+1] = copy
    end
    for _, p in pairs(prices) do result.prices[#result.prices+1] = p end
    LaTaverneAPI.priceCount = #result.prices
    return result
end
for _, event in ipairs({"TRADE_SKILL_SHOW", "TRADE_SKILL_CLOSE", "AUCTION_HOUSE_SHOW", "AUCTION_HOUSE_CLOSED", "AUCTION_HOUSE_BROWSE_RESULTS_UPDATED", "AUCTION_HOUSE_BROWSE_RESULTS_ADDED"}) do
    pcall(frame.RegisterEvent, frame, event)
end
frame:SetScript("OnEvent", function(_, event)
    if event == "TRADE_SKILL_SHOW" then
        professionOpen = true
        if C_Timer and C_Timer.After then C_Timer.After(1, function() pcall(captureRecipes) end) end
    elseif event == "TRADE_SKILL_CLOSE" then professionOpen = false
    elseif event == "AUCTION_HOUSE_SHOW" then auctionOpen = true
    elseif event == "AUCTION_HOUSE_CLOSED" then auctionOpen = false
    else captureAuctions() end
end)
