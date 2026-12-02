import { invoke } from '@tauri-apps/api/core';
import type {
  AudioDeviceList,
  DspParams,
  Preset,
  SavedWorkspace,
  TelemetrySnapshot,
} from './types';

export const api = {
  getDevices: () => invoke<AudioDeviceList>('get_devices'),
  setRouting: (
    inputId: string | null,
    primaryId: string | null,
    monitorId: string | null,
  ) =>
    invoke<void>('set_routing', {
      inputId,
      primaryId,
      monitorId,
    }),
  setMonitorEnabled: (enabled: boolean) =>
    invoke<void>('set_monitor_enabled', { enabled }),
  getParams: () => invoke<DspParams>('get_params'),
  setParams: (params: DspParams) => invoke<void>('set_params', { params }),
  getPresets: () => invoke<Preset[]>('get_presets'),
  createPreset: (name: string, params: DspParams) =>
    invoke<[Preset, Preset[]]>('create_preset', { name, params }),
  updatePreset: (id: string, params: DspParams) =>
    invoke<Preset[]>('update_preset', { id, params }),
  renamePreset: (id: string, newName: string) =>
    invoke<Preset[]>('rename_preset', { id, newName }),
  deletePreset: (id: string) => invoke<Preset[]>('delete_preset', { id }),
  getWorkspaceState: () => invoke<SavedWorkspace>('get_workspace_state'),
  saveWorkspace: (
    activePresetId: string | null,
    language: 'ru' | 'en' | null,
    params: DspParams,
  ) => invoke<void>('save_workspace', { activePresetId, language, params }),
  openVbcableFolder: () => invoke<void>('open_vbcable_folder'),
  getTelemetry: () => invoke<TelemetrySnapshot>('get_telemetry'),
  startAuditionRecord: (durationSecs: number) =>
    invoke<void>('start_audition_record', { durationSecs }),
  playAudition: (wet: boolean) => invoke<void>('play_audition', { wet }),
  setAuditionWet: (wet: boolean) => invoke<void>('set_audition_wet', { wet }),
  stopAudition: () => invoke<void>('stop_audition'),
};
