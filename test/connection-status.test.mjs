import test from 'node:test';
import assert from 'node:assert/strict';
import {connectionStatus} from '../public/connection-status.js';
const now=1700000000000;
const listing={address:'203.0.113.10:17828',lastReport:null,heartbeatTtlMs:90000,gameStatus:'unknown'};
test('a newly published listing warns about missing reports without claiming a port is blocked',()=>{
 const s=connectionStatus(listing,now);assert.equal(s.report.severity,'danger');assert.equal(s.report.title,'Server not reporting');assert.equal(s.connection.severity,'warning');assert.equal(s.connection.title,'Outside connection unverified');assert.deepEqual(s.ports,[17828,18228]);
});
test('expired and future-dated reports never present an online server as healthy',()=>{
 for(const lastReport of [now-90001,now+1]) {
  const s=connectionStatus({...listing,lastReport,gameStatus:'online'},now);assert.equal(s.fresh,false);assert.equal(s.report.severity,'danger');assert.equal(s.report.title,'Server reports have stopped');
 }
});
test('a fresh online report does not prove public reachability',()=>{
 const s=connectionStatus({...listing,lastReport:now-1000,gameStatus:'online'},now);assert.equal(s.report.severity,'success');assert.equal(s.connection.severity,'warning');
});
test('fresh unknown and explicitly offline game states stay distinct',()=>{
 assert.equal(connectionStatus({...listing,lastReport:now-1000},now).report.title,'Game status unknown');assert.equal(connectionStatus({...listing,lastReport:now-1000,gameStatus:'offline'},now).report.title,'Server reported offline');
});
test('reachability flags require a recent dated record with evidence',()=>{
 for(const status of ['verified','failed']) {
  for(const check of [{status},{status,checkedAt:now+1,evidence:'outside test'},{status,checkedAt:now-86400001,evidence:'outside test'},{status,checkedAt:now-1000,evidence:''}])assert.equal(connectionStatus({...listing,reachability:check},now).connection.severity,'warning');
 }
 assert.equal(connectionStatus({...listing,reachability:{status:'failed',checkedAt:now-1000,evidence:'outside test failed'}},now).connection.title,'Outside connection failed');
});
test('a recent outside check cannot hide stopped reporting',()=>{
 const s=connectionStatus({...listing,reachability:{status:'verified',checkedAt:now-1000,evidence:'outside player joined'}},now);assert.equal(s.connection.severity,'success');assert.equal(s.report.severity,'danger');
});
test('port help uses the configured address and never guesses from the game build',()=>{
 assert.deepEqual(connectionStatus({...listing,address:'host.example:7777'},now).ports,[7777,8177]);
 for(const address of ['unknown','host.example:0','host.example:65535','host.example:not-a-port'])assert.deepEqual(connectionStatus({...listing,address},now).ports,[]);
});


test('relay availability never implies a tested match or asks a host to forward home ports',()=>{
 const relay={...listing,connectionMode:'relay',relayStatus:'unavailable',lastReport:now-1000,gameStatus:'online',reachability:{status:'verified',checkedAt:now-1000,evidence:'earlier outside test'}};
 assert.equal(connectionStatus(relay,now).connection.title,'Relay not connected');
 const active=connectionStatus({...relay,relayStatus:'active',reachability:{}},now);
 assert.equal(active.connection.severity,'warning');assert.match(active.connection.message,/outside-player join/);
});
