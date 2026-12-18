//! Real-time voice sessions: Gemini Live and Fish Audio Realtime1-Mini
//! (OpenAI Realtime GA protocol).

pub mod audio;
pub mod events;
pub mod gate;
pub mod mic;
pub mod proto;
pub mod proto_openai;
pub mod relay;
pub mod session;
mod worker;
