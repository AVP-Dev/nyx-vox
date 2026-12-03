import { act, renderHook } from '@testing-library/react';
import { invoke } from '@tauri-apps/api/core';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/window', () => ({
    getCurrentWindow: () => ({
        setAlwaysOnTop: vi.fn().mockResolvedValue(undefined),
        hide: vi.fn().mockResolvedValue(undefined),
    }),
}));
vi.stubGlobal('localStorage', { getItem: () => null, setItem: vi.fn() });

const { useStore } = await import('@/store/useStore');
const { useRecording } = await import('./useRecording');

const options = {
    autoPaste: true,
    clearOnPaste: true,
    alwaysOnTop: false,
    appLanguage: 'en' as const,
    updateTarget: vi.fn().mockResolvedValue(undefined),
};

beforeEach(() => {
    useStore.getState().setTranscript('');
    useStore.getState().setProcessing(false);
    vi.mocked(invoke).mockReset();
    vi.spyOn(console, 'error').mockImplementation(() => {});
});

afterEach(() => vi.restoreAllMocks());

describe('recording failure', () => {
    it('opens a result and retains recognized words when ElevenLabs rejects the stop request', async () => {
        vi.mocked(invoke).mockRejectedValueOnce('ELEVENLABS:quota');
        useStore.getState().setTranscript('Recognized before the failure');
        const { result } = renderHook(() => useRecording(options));

        await act(() => result.current.triggerStop());

        expect(result.current.phase).toBe('result');
        expect(result.current.recordingFailure).toBe('quota');
        expect(useStore.getState().transcriptText).toBe('Recognized before the failure');
        expect(useStore.getState().isProcessing).toBe(false);
        expect(invoke).toHaveBeenCalledTimes(1);
        expect(invoke).toHaveBeenCalledWith('stop_recording', { streamedText: 'Recognized before the failure' });
    });

    it('shows a typed start error without replacing the previous transcript', async () => {
        vi.mocked(invoke).mockRejectedValueOnce('ELEVENLABS:auth');
        useStore.getState().setTranscript('Previous dictation');
        const { result } = renderHook(() => useRecording(options));

        await act(() => result.current.triggerStart());

        expect(result.current.phase).toBe('result');
        expect(result.current.recordingFailure).toBe('auth');
        expect(useStore.getState().transcriptText).toBe('Previous dictation');
        expect(invoke).not.toHaveBeenCalledWith('paste_text', expect.anything());
    });

    it('keeps diagnostic text out of the transcript and allows a new recording', async () => {
        vi.mocked(invoke).mockRejectedValueOnce('ELEVENLABS:auth').mockResolvedValueOnce(undefined);
        const { result } = renderHook(() => useRecording(options));

        await act(() => result.current.triggerStop());

        expect(result.current.phase).toBe('result');
        expect(useStore.getState().transcriptText).toBe('');
        await act(() => result.current.handlePaste());
        expect(invoke).toHaveBeenCalledTimes(1);

        await act(() => result.current.triggerStart());

        expect(result.current.phase).toBe('recording');
        expect(result.current.recordingFailure).toBeNull();
        expect(invoke).toHaveBeenLastCalledWith('start_recording');
    });
});

it('displays the finalized backend text without interpreting it a second time', async () => {
    const dictatedText = '{"content":"a JSON example"}';
    vi.mocked(invoke).mockResolvedValueOnce(dictatedText);
    const { result } = renderHook(() => useRecording({ ...options, autoPaste: false }));

    await act(() => result.current.triggerStop());

    expect(result.current.phase).toBe('result');
    expect(useStore.getState().transcriptText).toBe(dictatedText);
});

it.each(['...', 'Stale interim preview'])(
    'does not paste interim %j when the backend returns an empty final result',
    async (interim) => {
        vi.mocked(invoke).mockResolvedValueOnce('');
        useStore.getState().setTranscript(interim);
        const { result } = renderHook(() => useRecording(options));

        await act(() => result.current.triggerStop());

        expect(invoke).toHaveBeenCalledWith('stop_recording', { streamedText: interim });
        expect(invoke).not.toHaveBeenCalledWith('paste_text', expect.anything());
        expect(result.current.phase).toBe('idle');
        expect(useStore.getState().transcriptText).toBe('');
        expect(useStore.getState().isProcessing).toBe(false);
    },
);

it('auto-pastes the finalized number even when the interim preview differs', async () => {
    vi.mocked(invoke).mockResolvedValueOnce('Order 205').mockResolvedValueOnce(undefined);
    useStore.getState().setTranscript('Order 20');
    const { result } = renderHook(() => useRecording(options));

    await act(() => result.current.triggerStop());

    expect(invoke).toHaveBeenCalledWith('stop_recording', { streamedText: 'Order 20' });
    expect(invoke).toHaveBeenCalledWith('paste_text', { text: 'Order 205' });
    expect(result.current.phase).toBe('idle');
    expect(useStore.getState().transcriptText).toBe('');
});
