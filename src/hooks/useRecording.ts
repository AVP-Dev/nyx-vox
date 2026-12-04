import { useState, useCallback, useRef, useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useStore } from '@/store/useStore';
import type { Phase, AppLanguage } from '@/lib/types';

export interface UseRecordingOptions {
    autoPaste: boolean;
    clearOnPaste: boolean;
    alwaysOnTop: boolean;
    appLanguage: AppLanguage;
    updateTarget: (phase: Phase) => Promise<void>;
}

function elevenLabsFailure(error: unknown) {
    const code = typeof error === 'string' ? /^ELEVENLABS:(\w+)/.exec(error)?.[1] : undefined;
    switch (code) {
        case 'quota':
        case 'auth':
        case 'rate':
        case 'service':
        case 'network':
            return code;
        case undefined:
            return null;
        default:
            return 'unknown';
    }
}

type RecordingFailure = NonNullable<ReturnType<typeof elevenLabsFailure>> | 'generic';

export function useRecording(opts: UseRecordingOptions) {
    const { transcriptText, setProcessing, setTranscript } = useStore();
    const [aiStatus, setAiStatus] = useState('');
    const [recordingFailure, setRecordingFailure] = useState<RecordingFailure | null>(null);
    const [phase, setPhase] = useState<Phase>('idle');
    const isRec = phase === 'recording';
    const isProc = phase === 'processing';
    const isIdle = phase === 'idle';
    const phaseRef = useRef<Phase>('idle');
    const lastTriggerTime = useRef<number>(0);

    useEffect(() => { phaseRef.current = phase; }, [phase]);

    // Stable refs so event listeners don't re-subscribe on every value change
    const autoPasteRef = useRef(opts.autoPaste);
    useEffect(() => { autoPasteRef.current = opts.autoPaste; }, [opts.autoPaste]);

    const appLanguageRef = useRef(opts.appLanguage);
    useEffect(() => { appLanguageRef.current = opts.appLanguage; }, [opts.appLanguage]);

    const triggerStart = useCallback(async () => {
        // Start recording first; only clear the previous text once the
        // backend confirmed recording actually started, so a failed start
        // (no network/key/model) doesn't destroy the existing transcript.
        try {
            await invoke('start_recording');
            setRecordingFailure(null);
            setTranscript('');
            setAiStatus('');
            setPhase('recording');
        } catch (err) {
            console.error('start_recording failed:', err);
            const failure = elevenLabsFailure(err);
            if (failure) {
                setAiStatus('');
                setRecordingFailure(failure);
                setPhase('result');
                return;
            }
            setRecordingFailure(null);
            const msg = `Ошибка: ${err}`;
            // Keep the previous transcript if there is one — surface the
            // failure through the status area instead of wiping the text.
            if (transcriptText) {
                setAiStatus(msg);
                setPhase('result');
            } else {
                setTranscript(msg);
                setPhase('result');
            }
        }
    }, [setTranscript, setAiStatus, setPhase, transcriptText]);

    const triggerStop = useCallback(async () => {
        setPhase('processing');
        setProcessing(true);
        try {
            // Give 100ms for any in-flight interim streaming tick to write its final text
            await new Promise((resolve) => setTimeout(resolve, 100));

            // 1. Snapshot live streamed text from real-time transcription
            const currentLiveText = useStore.getState().transcriptText;
            const hasValidLiveText = !!(currentLiveText && 
                !currentLiveText.startsWith('Ошибка') && 
                !currentLiveText.startsWith('Error') && 
                currentLiveText.trim().length > 0);

            const processedText = await invoke<string>('stop_recording', {
                streamedText: hasValidLiveText ? currentLiveText : null,
            });

            if (processedText) {
                setTranscript(processedText);
                if (autoPasteRef.current) {
                    // handlePaste owns the phase transition (idle on success,
                    // result with an error message on failure) — no return here
                    // so the paste flow can never leave the UI stuck in 'processing'.
                    await handlePaste(processedText);
                } else {
                    setPhase('result');
                }
            } else {
                // Nothing was spoken or recording was silent/cancelled — smoothly return to idle pill
                setTranscript('');
                setPhase('idle');
            }
        } catch (err) {
            if (err === 'ALREADY_IDLE') return;
            console.error('stop_recording failed:', err);
            // Don't show a generic failure if we already have usable text from
            // interim streaming — the recognition itself succeeded, only the
            // post-processing or paste step failed. Typed ElevenLabs errors
            // still surface because they indicate a provider-side issue.
            const currentText = useStore.getState().transcriptText;
            const failure = elevenLabsFailure(err);
            if (failure || !currentText || currentText.trim().length === 0) {
                setAiStatus('');
                setRecordingFailure(failure || 'generic');
            }
            setPhase('result');
        } finally {
            setProcessing(false);
        }
    // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [setTranscript, setProcessing, setAiStatus]);

    const handlePaste = useCallback(async (explicitText?: string) => {
        const textToPaste = (typeof explicitText === 'string') ? explicitText : transcriptText;
        if (!textToPaste) return;
        try {
            setProcessing(true);
            await invoke('paste_text', { text: textToPaste });
            if (opts.clearOnPaste) setTranscript('');
            setPhase('idle');
            const { getCurrentWindow } = await import('@tauri-apps/api/window');
            const win = getCurrentWindow();
            await win.setAlwaysOnTop(opts.alwaysOnTop);
            await win.hide();
        } catch (err) {
            console.error(err);
            const msg = appLanguageRef.current === 'ru' ? 'Ошибка вставки' : 'Paste error';
            setTranscript(`[${msg}: ${err}]`);
            setPhase('result');
        } finally {
            setProcessing(false);
        }
    }, [transcriptText, opts.clearOnPaste, setTranscript, setProcessing, opts.alwaysOnTop]);

    const handleCopy = useCallback(async (explicitText?: string) => {
        const text = explicitText || transcriptText;
        if (text) {
            const { writeText } = await import('@tauri-apps/plugin-clipboard-manager');
            await writeText(text);
        }
    }, [transcriptText]);

    const handleTextSelection = useCallback(() => {
        const selection = window.getSelection();
        const selectedText = selection?.toString().trim() || '';
        if (selectedText.length > 0) {
            handleCopy(selectedText);
            setAiStatus('✓ Скопировано!');
            setTimeout(() => setAiStatus(''), 600);
        }
    }, [handleCopy]);

    // Stable refs for event listeners
    const handlersRefs = useRef({ triggerStart, triggerStop, handlePaste, updateTarget: opts.updateTarget });
    useEffect(() => {
        handlersRefs.current = { triggerStart, triggerStop, handlePaste, updateTarget: opts.updateTarget };
    }, [triggerStart, triggerStop, handlePaste, opts.updateTarget]);

    return {
        phase, setPhase, phaseRef,
        aiStatus, setAiStatus, recordingFailure,
        isRec, isProc, isIdle,
        triggerStart, triggerStop, handlePaste,
        handleCopy, handleTextSelection,
        lastTriggerTime,
        autoPasteRef, appLanguageRef, handlersRefs,
    };
}
