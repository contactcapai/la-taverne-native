const fs = require('node:fs');
const vm = require('node:vm');
const assert = require('node:assert/strict');
const html = fs.readFileSync('assets/youtube-player.html', 'utf8');
const script = html.match(/<script>([\s\S]*?)<\/script>/)[1];
let handlers, position = 0, state = 2, loads = 0, seeks = 0, volume = 0, timer;
const messages = [], elements = {};
const player = {
 cueVideoById(v) { loads++; position = v.startSeconds; },
 setVolume(v) { volume = v; },
 mute(){},unMute(){},
 playVideo() { state = 1; }, pauseVideo() { state = 2; },
 getPlayerState() { return state; },getCurrentTime() { return position; }, getDuration() { return 213; },
 seekTo(v) { seeks++; position = v; }
};
const context = {
 location: {origin:'https://taverne-native.esportdessacres.fr'},
 document: {getElementById(id) {return elements[id] ||= {};}, addEventListener(){}, createElement(){return {};}, head:{appendChild(){}}},
 setInterval(fn){timer=fn;},
 YT:{Player:function(_,options){handlers=options.events;loads++;position=options.playerVars.start;return player;}},
 ipc:{postMessage(text){messages.push(JSON.parse(text));}}
};
context.window=context;
vm.createContext(context);vm.runInContext(script,context);
assert.equal(messages[0].kind,'bridge_ready');
context.applyTaverne({id:'v1tW5sBiiQQ',position:10,paused:false,host:true,volume:35});
context.onYouTubeIframeAPIReady();handlers.onReady();
assert.equal(loads,1);assert.equal(state,1);assert.equal(volume,35);
context.applyTaverne({id:'v1tW5sBiiQQ',position:40,paused:false,host:true,volume:35});
assert.equal(seeks,0,'host clock must come from the player');assert.equal(loads,1);
context.applyTaverne({id:'v1tW5sBiiQQ',position:40,paused:false,host:false,volume:35});
assert.equal(position,40,'guest resynchronizes to the room');
context.applyTaverne({id:'v1tW5sBiiQQ',position:40,paused:true,host:false,volume:0});
assert.equal(state,2);assert.equal(volume,0);
context.taverneVisibility(false);assert.equal(state,2);
handlers.onAutoplayBlocked();assert.equal(elements.resume.hidden,false);assert.equal(messages.at(-1).kind,'blocked');
elements.resume.onclick();assert.equal(state,1);
handlers.onError({data:150});assert.match(elements.status.textContent,/interdit/);
assert.equal(messages.at(-1).code,150);
const count=messages.length;timer();assert.equal(messages.length,count,'error must not advance room clock');
context.applyTaverne({id:'INVALID',position:0,paused:false,host:true,volume:100});assert.equal(loads,1);
context.applyTaverne({id:'dQw4w9WgXcQ',position:0,paused:false,host:true,volume:40});assert.equal(loads,2);
handlers.onStateChange({data:0});assert.equal(messages.at(-1).kind,'ended');assert.equal(messages.at(-1).id,'dQw4w9WgXcQ');
console.log('OK: initial load, host/guest sync, pause, volume, visibility, autoplay, provider errors, invalid ids, next track.');
const second={...context};second.window=second;loads=0;vm.createContext(second);vm.runInContext(script,second);
second.onYouTubeIframeAPIReady();assert.equal(loads,0,'never create an iframe without a video id');
second.applyTaverne({id:'v1tW5sBiiQQ',position:0,paused:false,host:true,volume:0});assert.equal(loads,1);
console.log('OK: API-before-command initialization does not create an invalid player.');
