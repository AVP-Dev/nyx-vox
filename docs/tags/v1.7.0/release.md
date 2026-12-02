# NYX Vox v1.7.0 (Lower Idle Memory Use)

**Focus: Reduce background memory use for local Whisper**

This minor release changes Whisper model lifetime so NYX Vox can stay lightweight while running in the background.

---

### Highlights

* **Load Whisper on demand**: Removed startup preloading. The selected local model is loaded when a Whisper transcription first needs it.
* **Release idle model memory**: A background worker unloads cached Whisper models after five minutes without use, checking every 30 seconds and skipping models that are active.
* **Faster repeated dictation**: The loaded model remains cached during active use and for a five-minute idle window.

> **Behavior change:** The first local Whisper transcription after launch or after the idle unload can take longer while the model loads. Cloud STT modes no longer load a local Whisper model at startup.
