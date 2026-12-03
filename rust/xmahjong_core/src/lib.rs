#![allow(dead_code)]

pub mod analysis;
pub mod autoplay;
pub mod bridge;
pub mod config;
pub mod event_bus;
pub mod game_state;
pub mod logger;
pub mod mortal_adapter;
pub mod schema;
pub mod session;

use crate::bridge::Direction;
use crate::config::Platform;
use crate::session::HelperSession;
use jni::objects::{JByteArray, JClass, JFloatArray, JString};
use jni::sys::{jboolean, jbyteArray, jfloatArray, jint, jlong, jstring};
use jni::JNIEnv;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;

type SessionBox = Mutex<HelperSession>;

fn to_jstring(env: &JNIEnv, s: &str) -> jstring {
    env.new_string(s)
        .map(|js| js.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_xmahjong_helper_jni_MahjongCore_nativeInitLogging(
    _env: JNIEnv,
    _class: JClass,
) {
    #[cfg(target_os = "android")]
    {
        android_logger::init_once(
            android_logger::Config::default()
                .with_max_level(log::LevelFilter::Info)
                .with_tag("XMahjongCore"),
        );
    }
}

#[no_mangle]
pub extern "system" fn Java_com_xmahjong_helper_jni_MahjongCore_nativeGetVersion(
    env: JNIEnv,
    _class: JClass,
) -> jstring {
    to_jstring(&env, env!("CARGO_PKG_VERSION"))
}

#[no_mangle]
pub extern "system" fn Java_com_xmahjong_helper_jni_MahjongCore_nativeCreateSession(
    mut env: JNIEnv,
    _class: JClass,
    platform: JString,
) -> jlong {
    let res = catch_unwind(AssertUnwindSafe(|| {
        let plat_str: String = env
            .get_string(&platform)
            .map(|s| s.into())
            .unwrap_or_else(|_| "majsoul".to_string());
        let session = Box::new(Mutex::new(HelperSession::new(Platform::from_str_id(
            &plat_str,
        ))));
        Box::into_raw(session) as jlong
    }));
    res.unwrap_or(0)
}

#[no_mangle]
pub extern "system" fn Java_com_xmahjong_helper_jni_MahjongCore_nativeDestroySession(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    if handle == 0 {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        drop(Box::from_raw(handle as *mut SessionBox));
    }));
}

#[no_mangle]
pub extern "system" fn Java_com_xmahjong_helper_jni_MahjongCore_nativeSwitchPlatform(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    platform: JString,
) {
    if handle == 0 {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let plat_str: String = env
            .get_string(&platform)
            .map(|s| s.into())
            .unwrap_or_else(|_| "majsoul".to_string());
        let ptr = unsafe { &*(handle as *const SessionBox) };
        if let Ok(mut guard) = ptr.lock() {
            guard.switch_platform(Platform::from_str_id(&plat_str));
        }
    }));
}

#[no_mangle]
pub extern "system" fn Java_com_xmahjong_helper_jni_MahjongCore_nativeReset(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    if handle == 0 {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let ptr = unsafe { &*(handle as *const SessionBox) };
        if let Ok(mut guard) = ptr.lock() {
            guard.reset();
        }
    }));
}

/// ws_id: unique WebSocket connection id; direction: 0 = Up, 1 = Down
/// Returns updated HUD JSON if state changed, otherwise empty string.
#[no_mangle]
pub extern "system" fn Java_com_xmahjong_helper_jni_MahjongCore_nativeFeedFrame(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
    ws_id: jint,
    direction: jint,
    data: JByteArray,
) -> jstring {
    if handle == 0 {
        return to_jstring(&env, "");
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        let bytes = match env.convert_byte_array(data) {
            Ok(b) => b,
            Err(_) => return String::new(),
        };
        let dir = if direction == 0 {
            Direction::Up
        } else {
            Direction::Down
        };
        let ptr = unsafe { &*(handle as *const SessionBox) };
        if let Ok(mut guard) = ptr.lock() {
            if guard.feed_frame(ws_id.max(0) as u32, dir, &bytes) {
                return guard.hud_json();
            }
        }
        String::new()
    }));
    to_jstring(&env, &res.unwrap_or_default())
}

#[no_mangle]
pub extern "system" fn Java_com_xmahjong_helper_jni_MahjongCore_nativeGetHudJson(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jstring {
    if handle == 0 {
        return to_jstring(&env, "{}");
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        let ptr = unsafe { &*(handle as *const SessionBox) };
        if let Ok(guard) = ptr.lock() {
            return guard.hud_json();
        }
        "{}".to_string()
    }));
    to_jstring(&env, &res.unwrap_or_else(|_| "{}".to_string()))
}

#[no_mangle]
pub extern "system" fn Java_com_xmahjong_helper_jni_MahjongCore_nativeSetMortalEnabled(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    enabled: jboolean,
) {
    if handle == 0 {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let ptr = unsafe { &*(handle as *const SessionBox) };
        if let Ok(mut guard) = ptr.lock() {
            guard.set_mortal_enabled(enabled != 0);
        }
    }));
}

#[no_mangle]
pub extern "system" fn Java_com_xmahjong_helper_jni_MahjongCore_nativeTakeMortalObs(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jfloatArray {
    if handle == 0 {
        return std::ptr::null_mut();
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        let ptr = unsafe { &*(handle as *const SessionBox) };
        let obs = ptr
            .lock()
            .ok()
            .and_then(|mut guard| guard.take_mortal_obs());
        let Some(vec) = obs else {
            return std::ptr::null_mut();
        };
        match env.new_float_array(vec.len() as i32) {
            Ok(arr) => {
                if env.set_float_array_region(&arr, 0, &vec).is_ok() {
                    arr.into_raw()
                } else {
                    std::ptr::null_mut()
                }
            }
            Err(_) => std::ptr::null_mut(),
        }
    }));
    res.unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_xmahjong_helper_jni_MahjongCore_nativeSubmitMortalOutput(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
    va: JFloatArray,
) -> jstring {
    if handle == 0 {
        return to_jstring(&env, "");
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        let len = match env.get_array_length(&va) {
            Ok(l) if l > 0 => l as usize,
            _ => return String::new(),
        };
        let mut buf = vec![0.0_f32; len];
        if env.get_float_array_region(&va, 0, &mut buf).is_err() {
            return String::new();
        }
        let ptr = unsafe { &*(handle as *const SessionBox) };
        if let Ok(mut guard) = ptr.lock() {
            return guard.submit_mortal_output(&buf);
        }
        String::new()
    }));
    to_jstring(&env, &res.unwrap_or_default())
}

#[no_mangle]
pub extern "system" fn Java_com_xmahjong_helper_jni_MahjongCore_nativeTakeReachObs(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jfloatArray {
    if handle == 0 {
        return std::ptr::null_mut();
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        let ptr = unsafe { &*(handle as *const SessionBox) };
        let obs = ptr
            .lock()
            .ok()
            .and_then(|mut guard| guard.take_reach_obs());
        let Some(vec) = obs else {
            return std::ptr::null_mut();
        };
        match env.new_float_array(vec.len() as i32) {
            Ok(arr) => {
                if env.set_float_array_region(&arr, 0, &vec).is_ok() {
                    arr.into_raw()
                } else {
                    std::ptr::null_mut()
                }
            }
            Err(_) => std::ptr::null_mut(),
        }
    }));
    res.unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_xmahjong_helper_jni_MahjongCore_nativeSubmitReachOutput(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
    va: JFloatArray,
) -> jstring {
    if handle == 0 {
        return to_jstring(&env, "");
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        let len = match env.get_array_length(&va) {
            Ok(l) if l > 0 => l as usize,
            _ => return String::new(),
        };
        let mut buf = vec![0.0_f32; len];
        if env.get_float_array_region(&va, 0, &mut buf).is_err() {
            return String::new();
        }
        let ptr = unsafe { &*(handle as *const SessionBox) };
        if let Ok(mut guard) = ptr.lock() {
            return guard.submit_reach_output(&buf);
        }
        String::new()
    }));
    to_jstring(&env, &res.unwrap_or_default())
}

#[no_mangle]
pub extern "system" fn Java_com_xmahjong_helper_jni_MahjongCore_nativeBuildMatchGameFrame(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    mode_id: jint,
    msg_id: jint,
    fallback_version: JString,
) -> jbyteArray {
    if handle == 0 {
        return std::ptr::null_mut();
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        let ver: String = env
            .get_string(&fallback_version)
            .map(|s| s.into())
            .unwrap_or_default();
        let ptr = unsafe { &*(handle as *const SessionBox) };
        let frame = ptr.lock().ok().map(|guard| {
            guard.build_match_game_frame(mode_id.max(0) as u32, (msg_id & 0xffff) as u16, &ver)
        });
        let Some(bytes) = frame else {
            return std::ptr::null_mut();
        };
        env.byte_array_from_slice(&bytes)
            .map(|a| a.into_raw())
            .unwrap_or(std::ptr::null_mut())
    }));
    res.unwrap_or(std::ptr::null_mut())
}
