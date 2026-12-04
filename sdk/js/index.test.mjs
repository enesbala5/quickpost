import test from 'node:test';
import assert from 'node:assert/strict';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { runModule, serve } from './index.mjs';
import { PassThrough } from 'node:stream';
import { draft, post } from '../../examples/local-publisher/index.mjs';
const root=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'../..');
const input={requestId:'test-1',target:{platformId:'x',accountId:'default'},text:'  hello   world  ',media:[]};
test('publisher subprocess handles post, draft, and scheduled post offline for X and Threads',async()=>{
 const dir=path.join(root,'examples/local-publisher');
 for(const platformId of ['x','threads']) {
  const target={...input.target,platformId};
  const posted=await runModule(dir,'post',{...input,target}); assert.equal(posted.status,'published'); assert.match(posted.reference,new RegExp(platformId)); assert.match(posted.url,/example\.invalid/);
  const drafted=await runModule(dir,'draft',{...input,target}); assert.equal(drafted.status,'draft'); assert.ok(drafted.reference); assert.equal(drafted.url,undefined);
  const schedule={at:'2035-04-05T12:30:00+02:00'};
  const scheduled=await runModule(dir,'post',{...input,target,schedule}); assert.deepEqual(scheduled,{status:'scheduled',reference:`local-${platformId}-default-test-1`,at:schedule.at});
  const scheduledDraft=await runModule(dir,'draft',{...input,target,schedule}); assert.equal(scheduledDraft.status,'draft'); assert.equal(scheduledDraft.at,undefined);
 }
});
test('transform subprocess returns realistic normalized text and media',async()=>{
 const r=await runModule(path.join(root,'examples/trim-text'),'transform',input); assert.deepEqual(r,{text:'hello world',media:[]});
});
test('status subprocess returns platform-aware character count badge',async()=>{
 const r=await runModule(path.join(root,'examples/char-count'),'status',input); assert.deepEqual(r,[{text:'17/280 characters',tone:'muted'}]);
 const long={...input,text:'x'.repeat(281)};
 assert.deepEqual(await runModule(path.join(root,'examples/char-count'),'status',long),[{text:'281/280 characters',tone:'warning'}]);
});
test('ordinary exported publisher methods work without protocol subprocess', async () => {
 assert.equal((await draft(input)).status, 'draft');
 assert.equal((await post(input)).status, 'published');
 assert.equal((await post({...input,schedule:{at:'2035-04-05T12:30:00+02:00'}})).status, 'scheduled');
});
test('serve bridges a method to one host protocol response', async () => {
 const inputStream = new PassThrough();
 const outputStream = new PassThrough();
 let output = '';
 outputStream.setEncoding('utf8').on('data', chunk => { output += chunk; });
 const serving = serve({ draft }, { input: inputStream, output: outputStream });
 inputStream.end(JSON.stringify({version:1,method:'draft',input}));
 await serving;
 assert.deepEqual(JSON.parse(output), {ok:true,result:await draft(input)});
});
test('custom actions keep their IDs and malformed receipts report uncertainty', async () => {
 for (const status of ['completed', 'bad-receipt']) {
  const request = new PassThrough();
  const output = new PassThrough();
  let raw = '';
  output.setEncoding('utf8').on('data', chunk => { raw += chunk; });
  const done = serve({ spawn: async () => ({ status }) }, { input: request, output });
  request.end(JSON.stringify({version:1,method:'spawn',input}));
  await done;
  const envelope = JSON.parse(raw);
  if (status === 'completed') assert.deepEqual(envelope, {ok:true,result:{status}});
  else assert.equal(envelope.error.code, 'outcome_unknown');
 }
});
test('adapter rejects invalid inputs and unsupported publisher methods',async()=>{
 await assert.rejects(runModule(path.join(root,'examples/local-publisher'),'post',{...input,unexpected:true}),/Invalid module input/);
 await assert.rejects(runModule(path.join(root,'examples/local-publisher'),'status',input),/Publisher does not support status/);
 await assert.rejects(runModule(path.join(root,'adapters/karakeep'),'draft',input),/Publisher does not support draft/);
});
