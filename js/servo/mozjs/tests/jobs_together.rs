/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! Jobs of one page that follow each other run together. That changes nothing about their order, that of the embedder's tasks among them, or the realm they run in.

use std::cell::Cell;
use std::ffi::c_void;
use std::ptr;

use mozjs::context::JSContext;
use mozjs::glue::{CreateJobQueue, DeleteJobQueue, JobQueueTraps};
use mozjs::jsapi::{
    CurrentGlobalOrNull, GetExecutionGlobalFromJSMicroTask, IsJSMicroTask, JSMicroTask, JSObject,
    MutableHandleObject, OnNewGlobalHookOption, ToMaybeWrappedJSMicroTask,
};
use mozjs::jsval::{ObjectValue, PrivateValue, UndefinedValue};
use mozjs::realm::AutoRealm;
use mozjs::rooted;
use mozjs::rust::wrappers2::{
    EnqueueMicroTask, HasAnyMicroTasks, JS_DefineProperty, JS_DequeueNextMicroTask,
    JS_NewGlobalObject, RunJSMicroTask, SetJobQueue, JS_GC,
};
use mozjs::rust::{
    evaluate_script, CompileOptionsWrapper, HandleObject, JSEngine, RealmOptions, Runtime,
    SIMPLE_GLOBAL_CLASS,
};

thread_local! {
    /// Whether the embedder says which page queued a job: only then can jobs run together.
    static SAYS: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "C" fn data(
    cx: *mut mozjs::jsapi::JSContext,
    incumbent: MutableHandleObject,
    data: MutableHandleObject,
) -> bool {
    *incumbent.ptr = if SAYS.get() { CurrentGlobalOrNull(cx) } else { ptr::null_mut() };
    *data.ptr = ptr::null_mut();
    true
}

static TRAPS: JobQueueTraps = JobQueueTraps {
    getHostDefinedData: Some(data),
    getHostDefinedGlobal: None,
    runJobs: None,
    traceNonGCThingMicroTask: None,
};

const WORK: &str = "
    const say = what => log.push(who + what);
    async function steps(k, n) {
        for (let i = 0; i < n; i++) {
            say(k + i);
            await (i % 3 ? i : i % 2 ? Promise.resolve(i) : { then(done) { say('then'); done(i) } });
            if (word !== who || [].constructor !== Array) say('WRONG');
        }
        if (k === 'x') throw k;
        return k;
    }
    const word = who;
    function begin(other) {
        for (const k of ['a', 'b', 'x']) steps(k, 9).then(v => say('done' + v), e => say('failed' + e));
        // The other page's promise and function, and a function of this one that the other page gets.
        other.steps('o', 5).then(v => say('other' + v));
        Promise.resolve(1).then(other.say).then(() => say('back'));
        other.Promise.resolve(2).then(say);
        new Promise(() => { throw 1 }).catch(() => { throw 2 }).catch(e => say('caught' + e));
    }
    var api = { steps, say, Promise, begin };
";

fn run(cx: &mut JSContext, global: HandleObject, script: &str) -> String {
    let mut cx = AutoRealm::new_from_handle(cx, global);
    rooted!(&in(cx) let mut value = UndefinedValue());
    let options = CompileOptionsWrapper::new(&cx, c"test".to_owned(), 1);
    evaluate_script(&mut cx, global, script, value.handle_mut(), options).expect(script);
    if !value.is_string() {
        return String::new();
    }
    unsafe {
        mozjs::conversions::jsstr_to_string(&cx, ptr::NonNull::new(value.to_string()).unwrap())
    }
}

/// What the pages and the embedder did, in order, and how often the embedder was asked to run a job.
fn all(cx: &mut JSContext, says: bool) -> (String, usize) {
    SAYS.set(says);
    let hook = OnNewGlobalHookOption::FireOnNewGlobalHook;
    let options = RealmOptions::default();
    let mut runs = 0;
    unsafe {
        rooted!(&in(cx) let page = JS_NewGlobalObject(cx, &SIMPLE_GLOBAL_CLASS, ptr::null_mut(), hook, &*options));
        rooted!(&in(cx) let frame = JS_NewGlobalObject(cx, &SIMPLE_GLOBAL_CLASS, ptr::null_mut(), hook, &*options));
        for (own, other) in [(&page, &frame), (&frame, &page)] {
            let mut cx = AutoRealm::new_from_handle(cx, own.handle());
            rooted!(&in(cx) let value = ObjectValue(other.get()));
            assert!(JS_DefineProperty(&mut cx, own.handle(), c"across".as_ptr(), value.handle(), 0));
        }
        run(cx, page.handle(), "var who = 'page ', log = []");
        run(cx, frame.handle(), "var who = 'frame ', log = across.log");
        run(cx, page.handle(), WORK);
        run(cx, frame.handle(), WORK);
        for round in 0..30usize {
            run(cx, page.handle(), "begin(across.api)");
            EnqueueMicroTask(cx, &PrivateValue((round * 16 + 16) as *const c_void));
            run(cx, frame.handle(), "begin(across.api)");
            EnqueueMicroTask(cx, &PrivateValue((round * 16 + 24) as *const c_void));
            run(cx, page.handle(), "begin(across.api); begin(api)");
            while HasAnyMicroTasks(cx) {
                rooted!(&in(cx) let mut task = UndefinedValue());
                JS_DequeueNextMicroTask(cx, task.handle_mut());
                if !IsJSMicroTask(task.as_ptr()) {
                    run(cx, page.handle(), &format!("log.push('host {}'); steps('h', 2)", task.to_private() as usize));
                    continue;
                }
                rooted!(&in(cx) let job: *mut JSMicroTask = ToMaybeWrappedJSMicroTask(task.as_ptr()));
                rooted!(&in(cx) let home: *mut JSObject = GetExecutionGlobalFromJSMicroTask(job.get()));
                let mut cx = AutoRealm::new_from_handle(cx, home.handle());
                assert!(RunJSMicroTask(&mut cx, job.handle()));
                runs += 1;
                if runs % 97 == 0 {
                    JS_GC(&mut cx, mozjs::jsapi::GCReason::API);
                }
            }
        }
        (run(cx, page.handle(), "log.join()"), runs)
    }
}

#[test]
fn jobs_keep_their_order() {
    let engine = JSEngine::init().unwrap();
    let mut runtime = Runtime::new(engine.handle());
    let cx = runtime.cx();
    unsafe {
        let queue = CreateJobQueue(&TRAPS);
        SetJobQueue(cx, queue as *mut _);
        let (apart, each) = all(cx, false);
        let (together, fewer) = all(cx, true);
        assert!(apart.contains("frame donea") && apart.contains("host 16") && !apart.contains("WRONG"), "{apart}");
        assert_eq!(apart, together);
        assert!(fewer * 2 < each, "{fewer} against {each}");
        eprintln!("{each} jobs, {fewer} runs, {} characters", apart.len());
        SetJobQueue(cx, ptr::null_mut());
        DeleteJobQueue(queue);
    }
}
