dofile('addon/tests/smoke.lua')
ForeverDungeonJournal_NS={
    ORDER={'Test Dungeon'},DB={['Test Dungeon']={level='20-30',location='Test zone',quests={
        {id=1,name='Test quest',pickup='Test NPC',requires=20,faction='Both'},
        {id=2,name='Completed quest',pickup='Test NPC',requires=20,faction='Horde'}
    }}},QUEST_PREREQ_CHAINS={[1]={{id=3,name='First step'}}},
    QUEST_PREREQ_DETAILS={[3]={pickup='First NPC'}},
    LocalizeDungeonName=function()return 'Donjon de démonstration'end,
    LocalizeQuestField=function(_,_,fallback)return fallback end,
}
C_QuestLog={IsQuestFlaggedCompleted=function(id)return id==2 end,IsOnQuest=function(id)return id==3 end}
dofile('addon/LaTaverne/DungeonBridge.lua')
local list=LaTaverneAPI.Dungeons(function()return {}end)
assert(#list==1 and list[1].name=='Donjon de démonstration')
assert(list[1].quests[1].status=='todo' and list[1].quests[2].status=='done')
assert(list[1].quests[1].steps[1].status=='active')
assert(list[1].quests[1].steps[1].pickup=='First NPC')
SlashCmdList.LATAVERNE('capture')
local f=assert(io.open('addon/tests/generated-dungeon-snapshot.lua','wb'))
f:write('LaTaverneExport = ',string.format('%q',LaTaverneExport),'\nLaTaverneSettings = { ["angle"] = 220, }\n')
f:close()
local long=string.rep('é',1000)
local big={ORDER={},DB={}}
for i=1,61 do
    local key='Dungeon '..i;big.ORDER[i]=key
    local quests={}
    for j=1,80 do quests[j]={id=i*100+j,name=long,pickup=long,objective=long,note=long} end
    big.DB[key]={level='20-30',location=long,quests=quests}
end
ForeverDungeonJournal_NS=big
local bounded=LaTaverneAPI.Dungeons(function()return {}end)
assert(#bounded<=60 and LaTaverneAPI.journalState=='partial')
local count=0
for _,d in ipairs(bounded) do
    count=count+#d.quests
    for _,q in ipairs(d.quests) do assert(#q.name<=200 and #q.pickup<=600) end
end
assert(count<700 and count>0, 'byte budget must stop a large translated catalogue')
SlashCmdList.LATAVERNE('capture')
assert(#LaTaverneExport<1900000 and LaTaverneExport:find('catalogue partiel',1,true))
ForeverDungeonJournal_NS=nil
assert(#LaTaverneAPI.Dungeons(function()return {}end)==0)
assert(LaTaverneAPI.journalState=='missing')
print('PASS: optional journal, localized catalogue, quest progress, prerequisite pickup.')
