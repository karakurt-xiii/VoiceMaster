pub mod audio;
pub mod dsp;
pub mod presets;

use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};

use audio::{AudioDeviceList, AudioEngine, AuditionStatus, DiagnosticsSnapshot};
use dsp::DspParams;
use presets::{
    create_user_preset, delete_user_preset, load_all_presets, load_workspace_state,
    rename_user_preset, save_workspace_state, update_user_preset, DspParamsDto, Preset,
    SavedWorkspace,
};

#[derive(Clone, Debug, Serialize)]
pub struct MetersDto {
    pub input_rms_db: f32,
    pub input_peak_db: f32,
    pub output_rms_db: f32,
    pub output_peak_db: f32,
    pub comp_gr_db: f32,
    pub gate_open: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct TelemetrySnapshot {
    pub meters: MetersDto,
    pub diagnostics: DiagnosticsSnapshot,
    pub audition: AuditionStatus,
}

fn app_data_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
}

#[tauri::command]
fn get_devices() -> Result<AudioDeviceList, String> {
    audio::list_audio_devices()
}

#[tauri::command]
fn set_routing(
    engine: State<'_, AudioEngine>,
    input_id: Option<String>,
    primary_id: Option<String>,
    monitor_id: Option<String>,
) {
    engine.set_routing(input_id, primary_id, monitor_id);
}

#[tauri::command]
fn set_monitor_enabled(engine: State<'_, AudioEngine>, enabled: bool) {
    engine.set_monitor_enabled(enabled);
}

#[tauri::command]
fn get_params(engine: State<'_, AudioEngine>) -> DspParamsDto {
    engine.get_params().into()
}

#[tauri::command]
fn set_params(engine: State<'_, AudioEngine>, params: DspParamsDto) {
    engine.update_params(params.into());
}

#[tauri::command]
fn get_presets(app: AppHandle) -> Vec<Preset> {
    load_all_presets(&app_data_dir(&app))
}

#[tauri::command]
fn create_preset(
    app: AppHandle,
    name: String,
    params: DspParamsDto,
) -> Result<(Preset, Vec<Preset>), String> {
    create_user_preset(&app_data_dir(&app), name, params)
}

#[tauri::command]
fn update_preset(
    app: AppHandle,
    id: String,
    params: DspParamsDto,
) -> Result<Vec<Preset>, String> {
    update_user_preset(&app_data_dir(&app), &id, params)
}

#[tauri::command]
fn rename_preset(
    app: AppHandle,
    id: String,
    new_name: String,
) -> Result<Vec<Preset>, String> {
    rename_user_preset(&app_data_dir(&app), &id, new_name)
}

#[tauri::command]
fn delete_preset(app: AppHandle, id: String) -> Result<Vec<Preset>, String> {
    delete_user_preset(&app_data_dir(&app), &id)
}

#[tauri::command]
fn get_workspace_state(app: AppHandle) -> SavedWorkspace {
    load_workspace_state(&app_data_dir(&app))
}

#[tauri::command]
fn save_workspace(
    app: AppHandle,
    active_preset_id: Option<String>,
    language: Option<String>,
    params: DspParamsDto,
) {
    save_workspace_state(
        &app_data_dir(&app),
        &SavedWorkspace {
            active_preset_id,
            language,
            params,
        },
    );
}

#[tauri::command]
fn open_vbcable_folder() -> Result<(), String> {
    let exe = std::env::temp_dir()
        .join("VBCable46")
        .join("VBCABLE_Setup_x64.exe");
    if exe.exists() {
        std::process::Command::new("explorer.exe")
            .arg(format!("/select,{}", exe.display()))
            .spawn()
            .map_err(|e| format!("Не удалось открыть проводник: {}", e))?;
        Ok(())
    } else {
        Err("Файл VBCABLE_Setup_x64.exe не найден во временной папке".to_string())
    }
}

#[tauri::command]
fn get_telemetry(engine: State<'_, AudioEngine>) -> TelemetrySnapshot {
    let m = engine.get_meters();
    TelemetrySnapshot {
        meters: MetersDto {
            input_rms_db: m.input_rms_db,
            input_peak_db: m.input_peak_db,
            output_rms_db: m.output_rms_db,
            output_peak_db: m.output_peak_db,
            comp_gr_db: m.comp_gr_db,
            gate_open: m.gate_open,
        },
        diagnostics: engine.get_diagnostics(),
        audition: engine.get_audition_status(),
    }
}

#[tauri::command]
fn start_audition_record(engine: State<'_, AudioEngine>, duration_secs: u32) {
    engine.start_audition_recording(duration_secs);
}

#[tauri::command]
fn play_audition(engine: State<'_, AudioEngine>, wet: bool) {
    engine.play_audition(wet);
}

#[tauri::command]
fn set_audition_wet(engine: State<'_, AudioEngine>, wet: bool) {
    engine.set_audition_wet(wet);
}

#[tauri::command]
fn stop_audition(engine: State<'_, AudioEngine>) {
    engine.stop_audition();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let engine = AudioEngine::new(DspParams::default());

    tauri::Builder::default()
        .setup(|app| {
            let state = load_workspace_state(&app_data_dir(app.handle()));
            let engine: State<'_, AudioEngine> = app.state();
            engine.update_params(state.params.into());
            Ok(())
        })
        .manage(engine)
        .invoke_handler(tauri::generate_handler![
            get_devices,
            set_routing,
            set_monitor_enabled,
            get_params,
            set_params,
            get_presets,
            create_preset,
            update_preset,
            rename_preset,
            delete_preset,
            get_workspace_state,
            save_workspace,
            open_vbcable_folder,
            get_telemetry,
            start_audition_record,
            play_audition,
            set_audition_wet,
            stop_audition,
        ])
        .run(tauri::generate_context!())
        .expect("error while running VoiceMaster");
}
