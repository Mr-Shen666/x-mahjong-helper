use crate::bridge::Direction;
use crate::session::HelperSession;
use jni::objects::{JByteArray, JClass, JString};
use jni::sys::{jboolean, jint, jlong, jstring};
use jni::JNIEnv;
mod handles;
use handles::with_session;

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
    _env: JNIEnv,
    _class: JClass,
) -> jlong {
    handles::create()
}

#[no_mangle]
pub extern "system" fn Java_com_xmahjong_helper_jni_MahjongCore_nativeDestroySession(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    handles::destroy(handle);
}

#[no_mangle]
pub extern "system" fn Java_com_xmahjong_helper_jni_MahjongCore_nativeReset(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    with_session(handle, || (), |session| session.reset());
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
    let updated = with_session(handle, String::new, |session| {
        let Ok(bytes) = env.convert_byte_array(data) else {
            return String::new();
        };
        let dir = if direction == 0 {
            Direction::Up
        } else {
            Direction::Down
        };
        if session.feed_frame(ws_id.max(0) as u32, dir, &bytes) {
            session.hud_json()
        } else {
            String::new()
        }
    });
    to_jstring(&env, &updated)
}

#[no_mangle]
pub extern "system" fn Java_com_xmahjong_helper_jni_MahjongCore_nativeGetHudJson(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jstring {
    let json = with_session(handle, || "{}".to_string(), |session| session.hud_json());
    to_jstring(&env, &json)
}

#[no_mangle]
pub extern "system" fn Java_com_xmahjong_helper_jni_MahjongCore_nativeSetPrismReady(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
    ready: jboolean,
) {
    with_session(handle, || (), |session| session.set_prism_ready(ready != 0));
}

#[no_mangle]
pub extern "system" fn Java_com_xmahjong_helper_jni_MahjongCore_nativeTakePrismEvents(
    env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jstring {
    let events = with_session(handle, String::new, HelperSession::take_prism_events);
    to_jstring(&env, &events)
}

#[no_mangle]
pub extern "system" fn Java_com_xmahjong_helper_jni_MahjongCore_nativeSubmitPrismCandidates(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    candidates: JString,
    forced: jboolean,
) -> jstring {
    let Ok(candidates) = env.get_string(&candidates) else {
        return to_jstring(&env, "");
    };
    let candidates: String = candidates.into();
    let json = with_session(handle, String::new, |session| {
        session.submit_prism_candidates(&candidates, forced != 0)
    });
    to_jstring(&env, &json)
}
