-- No game access. Tests passive acquisition and partial-recipe behavior.
dofile('addon/tests/smoke.lua')
local event
CreateFrame=function()return{RegisterEvent=function()end,SetScript=function(_,_,fn)event=fn end}end
GetItemInfo=function(id)return 'Objet '..id end
C_Timer.After=function(_,fn)fn()end
local linked=false
C_TradeSkillUI={
    IsTradeSkillLinked=function()return linked end,
    GetFilteredRecipeIDs=function()return{10,11,12}end,
    GetRecipeInfo=function(id)return{name='Recette '..id,learned=id~=12,relativeDifficulty=id==10 and 0 or nil,type=id==11 and 'easy' or nil}end,
    GetTradeSkillDisplayName=function()return 'Couture'end,
    GetRecipeSchematic=function(id)return{quantityMin=1,quantityMax=2,outputItemID=900,
        reagentSlotSchematics={{required=true,quantityRequired=3,reagents=id==10 and {{itemID=456}} or {{itemID=456},{itemID=457}}}}}end,
}
local calls=0
C_AuctionHouse={GetBrowseResults=function()calls=calls+1;return{{itemKey={itemID=456},minPrice=1250},{itemKey={itemID=900},minPrice=0}}end}
dofile('addon/LaTaverne/Economy.lua')
event(nil,'AUCTION_HOUSE_BROWSE_RESULTS_UPDATED');assert(calls==0,'no reads outside AH')
event(nil,'TRADE_SKILL_SHOW');event(nil,'TRADE_SKILL_CLOSE')
local result=LaTaverneAPI.Economy(function()return{}end,{})
assert(#result.recipes==2,'unlearned recipes excluded')
local byID={};for _,r in ipairs(result.recipes)do byID[r.id]=r end
assert(byID[10].complete and #byID[10].reagents==1 and byID[10].outputMax==2)
assert(not byID[11].complete,'alternative quality reagents must not be silently selected')
assert(byID[10].difficulty=='optimal' and byID[11].difficulty=='easy','skill-up colour kept from either field')
event(nil,'AUCTION_HOUSE_SHOW');event(nil,'AUCTION_HOUSE_BROWSE_RESULTS_UPDATED');event(nil,'AUCTION_HOUSE_CLOSED')
result=LaTaverneAPI.Economy(function()return{}end,{})
assert(#result.prices==1 and result.prices[1].copper==1250 and result.prices[1].market=='Royaume / Horde')
Auctionator={API={v1={GetAuctionPriceByItemID=function()return 2000 end,GetAuctionAgeByItemID=function()return 2 end}}}
result=LaTaverneAPI.Economy(function()return{}end,{{id=456},{id=457}})
for _,p in ipairs(result.prices)do if p.id==456 then assert(p.copper==1250,'old provider quote must not replace fresh AH')end end
-- WoW Forever only exposes the namespaced item getter; the old global may be absent.
local oldGetItemInfo=GetItemInfo
GetItemInfo=nil;C_Item={GetItemInfo=function(id)return 'Nom moderne '..id end}
result=LaTaverneAPI.Economy(function()return{}end,{{id=777}})
for _,p in ipairs(result.prices)do if p.id==777 then assert(p.name=='Nom moderne 777')end end
C_Item=nil
result=LaTaverneAPI.Economy(function()return{}end,{{id=778}})
local seen=false
for _,p in ipairs(result.prices)do if p.id==778 then seen=true;assert(p.name=='Objet 778','no getter at all must not fail')end end
assert(seen)
GetItemInfo=oldGetItemInfo
Auctionator.API.v1.GetAuctionAgeByItemID=nil
result=LaTaverneAPI.Economy(function()return{}end,{{id=999}})
for _,p in ipairs(result.prices)do assert(p.id~=999,'unknown price age is not a fresh quote')end
C_TradeSkillUI.GetRecipeInfo=function()error('unsupported')end
event(nil,'TRADE_SKILL_SHOW')
assert(#LaTaverneAPI.Economy(function()return{}end,{}).recipes==2,'last observation preserved on errors')
event(nil,'TRADE_SKILL_CLOSE')
SlashCmdList.LATAVERNE('capture')
local f=assert(io.open('addon/tests/generated-economy-snapshot.lua','wb'))
f:write('LaTaverneExport = ',string.format('%q',LaTaverneExport),'\n');f:close()
print('PASS: learned and partial recipes, passive AH, markets, zero-price exclusion, provider age, preservation and JSON export.')
