//! User preset management (create, rename, update, delete) and working-state persistence.
//! Kept separate from `dsp/` so the DSP core remains 100% `std`-only.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::dsp::DspParams;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct DspParamsDto {
    pub bypass: bool,
    pub input_gain_db: f32,
    pub hpf_freq: f32,
    pub gate_threshold_db: f32,
    pub gate_ratio: f32,
    pub gate_range_db: f32,
    pub pitch_semitones: f32,
    pub formant_semitones: f32,
    pub crossover_freq: f32,
    pub cepstral_lifter: u32,
    pub low_latency_hop: bool,
    pub eq_body_freq: f32,
    pub eq_body_gain_db: f32,
    pub eq_body_q: f32,
    pub eq_mud_freq: f32,
    pub eq_mud_gain_db: f32,
    pub eq_mud_q: f32,
    pub eq_presence_freq: f32,
    pub eq_presence_gain_db: f32,
    pub eq_presence_q: f32,
    pub eq_air_freq: f32,
    pub eq_air_gain_db: f32,
    pub eq_air_q: f32,
    pub warmth: f32,
    pub deesser_threshold_db: f32,
    pub deesser_max_reduction_db: f32,
    pub comp_threshold_db: f32,
    pub comp_ratio: f32,
    pub comp_attack_ms: f32,
    pub comp_release_ms: f32,
    pub comp_makeup_db: f32,
    pub output_gain_db: f32,
    pub limiter_ceiling_db: f32,
}

impl Default for DspParamsDto {
    fn default() -> Self {
        DspParams::default().into()
    }
}

impl From<DspParams> for DspParamsDto {
    fn from(p: DspParams) -> Self {
        Self {
            bypass: p.bypass,
            input_gain_db: p.input_gain_db,
            hpf_freq: p.hpf_freq,
            gate_threshold_db: p.gate_threshold_db,
            gate_ratio: p.gate_ratio,
            gate_range_db: p.gate_range_db,
            pitch_semitones: p.pitch_semitones,
            formant_semitones: p.formant_semitones,
            crossover_freq: p.crossover_freq,
            cepstral_lifter: p.cepstral_lifter,
            low_latency_hop: p.low_latency_hop,
            eq_body_freq: p.eq_body_freq,
            eq_body_gain_db: p.eq_body_gain_db,
            eq_body_q: p.eq_body_q,
            eq_mud_freq: p.eq_mud_freq,
            eq_mud_gain_db: p.eq_mud_gain_db,
            eq_mud_q: p.eq_mud_q,
            eq_presence_freq: p.eq_presence_freq,
            eq_presence_gain_db: p.eq_presence_gain_db,
            eq_presence_q: p.eq_presence_q,
            eq_air_freq: p.eq_air_freq,
            eq_air_gain_db: p.eq_air_gain_db,
            eq_air_q: p.eq_air_q,
            warmth: p.warmth,
            deesser_threshold_db: p.deesser_threshold_db,
            deesser_max_reduction_db: p.deesser_max_reduction_db,
            comp_threshold_db: p.comp_threshold_db,
            comp_ratio: p.comp_ratio,
            comp_attack_ms: p.comp_attack_ms,
            comp_release_ms: p.comp_release_ms,
            comp_makeup_db: p.comp_makeup_db,
            output_gain_db: p.output_gain_db,
            limiter_ceiling_db: p.limiter_ceiling_db,
        }
    }
}

impl From<DspParamsDto> for DspParams {
    fn from(p: DspParamsDto) -> Self {
        Self {
            bypass: p.bypass,
            input_gain_db: p.input_gain_db,
            hpf_freq: p.hpf_freq,
            gate_threshold_db: p.gate_threshold_db,
            gate_ratio: p.gate_ratio,
            gate_range_db: p.gate_range_db,
            pitch_semitones: p.pitch_semitones,
            formant_semitones: p.formant_semitones,
            crossover_freq: p.crossover_freq,
            cepstral_lifter: p.cepstral_lifter,
            low_latency_hop: p.low_latency_hop,
            eq_body_freq: p.eq_body_freq,
            eq_body_gain_db: p.eq_body_gain_db,
            eq_body_q: p.eq_body_q,
            eq_mud_freq: p.eq_mud_freq,
            eq_mud_gain_db: p.eq_mud_gain_db,
            eq_mud_q: p.eq_mud_q,
            eq_presence_freq: p.eq_presence_freq,
            eq_presence_gain_db: p.eq_presence_gain_db,
            eq_presence_q: p.eq_presence_q,
            eq_air_freq: p.eq_air_freq,
            eq_air_gain_db: p.eq_air_gain_db,
            eq_air_q: p.eq_air_q,
            warmth: p.warmth,
            deesser_threshold_db: p.deesser_threshold_db,
            deesser_max_reduction_db: p.deesser_max_reduction_db,
            comp_threshold_db: p.comp_threshold_db,
            comp_ratio: p.comp_ratio,
            comp_attack_ms: p.comp_attack_ms,
            comp_release_ms: p.comp_release_ms,
            comp_makeup_db: p.comp_makeup_db,
            output_gain_db: p.output_gain_db,
            limiter_ceiling_db: p.limiter_ceiling_db,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub params: DspParamsDto,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedWorkspace {
    pub active_preset_id: Option<String>,
    pub language: Option<String>,
    pub params: DspParamsDto,
}

impl Default for SavedWorkspace {
    fn default() -> Self {
        Self {
            active_preset_id: Some("clean-voice".to_string()),
            language: None,
            params: DspParamsDto::default(),
        }
    }
}

fn presets_file(dir: &Path) -> PathBuf {
    dir.join("user_presets.json")
}

fn workspace_file(dir: &Path) -> PathBuf {
    dir.join("workspace_state.json")
}

fn write_presets(app_dir: &Path, list: &[Preset]) -> Result<(), String> {
    fs::create_dir_all(app_dir).map_err(|e| format!("Ошибка создания каталога: {}", e))?;
    let json = serde_json::to_string_pretty(list)
        .map_err(|e| format!("Ошибка сериализации пресетов: {}", e))?;
    fs::write(presets_file(app_dir), json)
        .map_err(|e| format!("Ошибка записи пресетов: {}", e))
}

pub fn load_all_presets(app_dir: &Path) -> Vec<Preset> {
    let path = presets_file(app_dir);
    if !path.exists() {
        let default_list = vec![Preset {
            id: "clean-voice".to_string(),
            name: "Clean Voice".to_string(),
            params: DspParamsDto::default(),
        }];
        let _ = write_presets(app_dir, &default_list);
        return default_list;
    }
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<Preset>>(&s).ok())
        .unwrap_or_default()
}

pub fn create_user_preset(
    app_dir: &Path,
    name: String,
    params: DspParamsDto,
) -> Result<(Preset, Vec<Preset>), String> {
    let clean_name = name.trim().to_string();
    if clean_name.is_empty() {
        return Err("Введите название пресета".to_string());
    }
    let mut list = load_all_presets(app_dir);
    let id = format!(
        "preset-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let created = Preset {
        id: id.clone(),
        name: clean_name,
        params,
    };
    list.push(created.clone());
    write_presets(app_dir, &list)?;
    Ok((created, list))
}

pub fn update_user_preset(
    app_dir: &Path,
    id: &str,
    params: DspParamsDto,
) -> Result<Vec<Preset>, String> {
    let mut list = load_all_presets(app_dir);
    if let Some(item) = list.iter_mut().find(|p| p.id == id) {
        item.params = params;
        write_presets(app_dir, &list)?;
    }
    Ok(list)
}

pub fn rename_user_preset(
    app_dir: &Path,
    id: &str,
    new_name: String,
) -> Result<Vec<Preset>, String> {
    let clean = new_name.trim().to_string();
    if clean.is_empty() {
        return Err("Название пресета не может быть пустым".to_string());
    }
    let mut list = load_all_presets(app_dir);
    if let Some(item) = list.iter_mut().find(|p| p.id == id) {
        item.name = clean;
        write_presets(app_dir, &list)?;
    }
    Ok(list)
}

pub fn delete_user_preset(app_dir: &Path, id: &str) -> Result<Vec<Preset>, String> {
    let mut list = load_all_presets(app_dir);
    list.retain(|p| p.id != id);
    write_presets(app_dir, &list)?;
    Ok(list)
}

pub fn load_workspace_state(app_dir: &Path) -> SavedWorkspace {
    fs::read_to_string(workspace_file(app_dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_workspace_state(app_dir: &Path, state: &SavedWorkspace) {
    if fs::create_dir_all(app_dir).is_ok() {
        if let Ok(json) = serde_json::to_string_pretty(state) {
            let _ = fs::write(workspace_file(app_dir), json);
        }
    }
}
