// The page headless Edge ran at http://tauri.localhost/#1, then again at #2, with a new
// --user-data-dir; leveldb/ is that profile's "Local Storage/leveldb". Invented data only.
const song = {id:'import-fixture-1',title:'Test song ひばりの歌 🎵 Ünïcode',label:'Your song · 0:05',minutes:'Short section',tag:'YOUR SONG',chapter:2,description:'Learn this section of your song, one note at a time.',syllable:'mm',intervals:[0,2,4],beats:[0.6,0.8,1.2],bpm:60,lyrics:['ら','Ωμέγα','la'],phraseBreaks:[1],steps:[],tip:'Keep every note comfortable.',why:'Learn your own song in manageable sections.',listenFor:'The musical shape of the phrase, with an easy sound.',coachKey:'imported',suggestedBase:60}
const round = (id, accuracy) => ({id,date:'2026-01-02T03:04:05.000Z',exercise:id,seconds:30,samples:50,accuracy,offset:20,steadiness:20,low:60,high:64,base:55,mode:'phrase',gentle:true,notes:[{step:0,midi:60,samples:12,accuracy:80,offset:-5}],coverage:0.9,voicedSeconds:12,participation:0.8})
if (location.hash === '#1') {
  localStorage.setItem('voiceremedy.preferences.v1', JSON.stringify({base:48,voice:true,gentle:false,mode:'echo'}))
  localStorage.setItem('voiceremedy.songs.v1', JSON.stringify([song, {id:'import-broken',intervals:[]}]))
  // Latin-1 storage with a byte above ASCII; the second row is out of bounds.
  localStorage.setItem('voiceremedy.sessions.v1', JSON.stringify([round('café', 60), round('bad', 200)]))
} else {
  // Written in a second run: it must win over the first run's value.
  localStorage.setItem('voiceremedy.preferences.v1', JSON.stringify({liveHints:false,base:55,voice:false,gentle:true,mode:'phrase',lessonId:'import-fixture-1',locale:'de'}))
}
document.body.textContent = 'stored ' + location.origin + ' ' + localStorage.length
