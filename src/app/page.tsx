"use client";

import React, { Suspense, lazy, useCallback } from 'react';
import { motion } from 'framer-motion';
import { useStore } from '@/store/useStore';

// Hooks
import { useSettings } from '@/hooks/useSettings';
import { useRecording } from '@/hooks/useRecording';
import { useWindowManager } from '@/hooks/useWindowManager';
import { useInitialSettings } from '@/hooks/useInitialSettings';
import { useTargetApp } from '@/hooks/useTargetApp';
import { useTauriEvents } from '@/hooks/useTauriEvents';
import { useKeyboardShortcuts } from '@/hooks/useKeyboardShortcuts';

// Components
import { HeaderBar } from '@/components/HeaderBar';
import { ResultPane } from '@/components/ResultPane';
import { DICTIONARY } from '@/components/settings/translations';
import { ActionBar } from '@/components/ActionBar';

// Utilities
import { usesCompactPill } from '@/lib/windowSizes';

// Lazy-loaded heavy panels
const SettingsPanel = lazy(() =>
    import('@/components/SettingsPanel').then(m => ({ default: m.SettingsPanel }))
);
const WelcomeOverlay = lazy(() =>
    import('@/components/WelcomeOverlay').then(m => ({ default: m.WelcomeOverlay }))
);

export default function Home() {
    const {
        transcriptText,
        setProcessing,
        setTranscript,
        compactResultWindow,
        liveStreamPreview,
    } = useStore();

    // --- Settings ---
    const settings = useSettings();

    // --- Target App (before recording so updateTarget can be passed) ---
    const { targetApp, updateTarget } = useTargetApp();

    // --- Recording ---
    const rec = useRecording({
        autoPaste: settings.autoPaste,
        clearOnPaste: settings.clearOnPaste,
        alwaysOnTop: settings.alwaysOnTop,
        appLanguage: settings.appLanguage,
        updateTarget,
    });

    // Formatting status lives alongside recording state
    const [formattingStatus, setFormattingStatus] = React.useState<string | null>(null);

    // Extract stable reference for useCallback deps
    const rawTriggerStart = rec.triggerStart;

    // Wrapper that also clears formatting status on start
    const triggerStart = useCallback(async () => {
        setFormattingStatus(null);
        await rawTriggerStart();
    }, [rawTriggerStart]);

    // --- Initial Settings Load ---
    const { showWelcome, setShowWelcome, isVisible, permsMissing } = useInitialSettings({
        setSttMode: settings.setSttMode,
        setAppLanguage: settings.setAppLanguage,
        setAutoPaste: settings.setAutoPaste,
        setClearOnPaste: settings.setClearOnPaste,
        setStartMinimized: settings.setStartMinimized,
        setAlwaysOnTop: settings.setAlwaysOnTop,
        setAutoPauseMedia: settings.setAutoPauseMedia,
        setNoiseGate: settings.setNoiseGate,
        setAudioGain: settings.setAudioGain,
        setFormattingMode: settings.setFormattingMode,
        setLastActiveFormatting: settings.setLastActiveFormatting,
        setFormattingStyle: settings.setFormattingStyle,
        setVadAutoStop: settings.setVadAutoStop,
        setVadSilenceTimeout: settings.setVadSilenceTimeout,
        setCustomModels: settings.setCustomModels,
        setShowWelcome: () => {}, // local state managed by useInitialSettings
        setIsVisible: () => {},   // local state managed by useInitialSettings
    });

    // --- Window Manager ---
    const isOverlay = settings.showSettings || showWelcome;
    const failureMessage = rec.recordingFailure
        ? DICTIONARY[settings.appLanguage].recordingErrors[rec.recordingFailure]
        : '';
    const autoPasteResult = settings.autoPaste && !failureMessage;
    const isCompact = (rec.phase === 'recording' || rec.phase === 'processing')
        || (autoPasteResult && rec.phase === 'result');
    const { containerRef, scrollRef, size } = useWindowManager({
        phase: rec.phase,
        isIdle: rec.isIdle,
        isOverlay,
        isCompact,
        compactResultWindow,
        liveStreamPreview,
        isVisible,
        showSettings: settings.showSettings,
        showWelcome,
        showQuickMenu: settings.showQuickMenu,
        alwaysOnTop: settings.alwaysOnTop,
        transcriptTextLength: (transcriptText?.length || 0) + failureMessage.length,
    });

    // --- Tauri Events ---
    useTauriEvents({
        setTranscript,
        setPhase: rec.setPhase,
        setFormattingStatus,
        setSttMode: settings.setSttMode,
        setAiStatus: rec.setAiStatus,
        setShowSettings: settings.setShowSettings,
        setShowWelcome,
        phaseRef: rec.phaseRef,
        appLanguageRef: rec.appLanguageRef,
        autoPasteRef: rec.autoPasteRef,
        handlersRefs: rec.handlersRefs,
        lastTriggerTime: rec.lastTriggerTime,
    });

    // Keep handlersRefs in sync with the wrapping triggerStart
    React.useEffect(() => {
        rec.handlersRefs.current = {
            triggerStart,
            triggerStop: rec.triggerStop,
            handlePaste: rec.handlePaste,
            updateTarget,
        };
    }, [triggerStart, rec.triggerStop, rec.handlePaste, updateTarget, rec.handlersRefs]);

    // --- Keyboard Shortcuts ---
    useKeyboardShortcuts({
        handlePaste: rec.handlePaste,
        setTranscript,
        setPhase: rec.setPhase,
        phaseRef: rec.phaseRef,
    });

    // --- Update target on phase change ---
    React.useEffect(() => { updateTarget(rec.phase); }, [rec.phase, updateTarget]);

    // --- Derived values ---
    const lang = settings.appLanguage;
    const compactPill = !isOverlay && !(rec.isIdle && settings.showQuickMenu) && usesCompactPill({
        compactResultWindow, isIdle: rec.isIdle, isCompact, phase: rec.phase,
    });
    const card = (rec.phase === 'result' && !autoPasteResult) || rec.phase === 'editing';
    const menu = rec.isIdle && settings.showQuickMenu;

    return (
        <main className="w-screen h-screen overflow-hidden bg-transparent font-sans antialiased pointer-events-none">
            {isVisible && (
                <div
                    ref={containerRef}
                    data-tauri-drag-region
                    style={{ width: size[0], height: size[1] }}
                    className={`pointer-events-auto flex flex-col overflow-hidden ${isOverlay || compactPill ? '' : `bg-panel ring-1 ring-inset ring-subtle ${card ? 'rounded-xl p-4 gap-3' : menu ? 'rounded-lg' : 'rounded-full'}`}`}
                >
                    {settings.showSettings ? (
                        <div className="w-full h-full flex flex-col">
                            <Suspense fallback={<div className="w-full h-full" />}>
                                <SettingsPanel
                                    onClose={() => settings.setShowSettings(false)}
                                    lang={lang}
                                    onLanguageToggle={settings.handleLanguageToggle}
                                    autoPaste={settings.autoPaste}
                                    clearOnPaste={settings.clearOnPaste}
                                    startMinimized={settings.startMinimized}
                                    onToggleAutoPaste={(v) => { settings.setAutoPaste(v); import('@tauri-apps/api/core').then(({ invoke }) => invoke('set_auto_paste', { enabled: v })); }}
                                    onToggleClearOnPaste={(v) => { settings.setClearOnPaste(v); import('@tauri-apps/api/core').then(({ invoke }) => invoke('set_clear_on_paste', { enabled: v })); }}
                                    onToggleStartMinimized={(v) => { settings.setStartMinimized(v); import('@tauri-apps/api/core').then(({ invoke }) => invoke('set_start_minimized', { minimized: v })); }}
                                    alwaysOnTop={settings.alwaysOnTop}
                                    onToggleAlwaysOnTop={(v) => { settings.setAlwaysOnTop(v); import('@tauri-apps/api/core').then(({ invoke }) => invoke('set_always_on_top', { enabled: v })); }}
                                    autoPauseMedia={settings.autoPauseMedia}
                                    handleToggleAutoPauseMedia={(v) => { settings.setAutoPauseMedia(v); import('@tauri-apps/api/core').then(({ invoke }) => invoke('set_auto_pause', { pause: v })); }}
                                    formattingStyle={settings.formattingStyle}
                                    onSetFormattingStyle={(s) => { settings.setFormattingStyle(s); import('@tauri-apps/api/core').then(({ invoke }) => invoke('set_formatting_style', { style: s })); }}
                                    sttMode={settings.sttMode}
                                    onSetSttMode={settings.setSttMode}
                                    formattingMode={settings.formattingMode}
                                    onSetFormattingMode={settings.handleFormattingModeChange}
                                    noiseGate={settings.noiseGate}
                                    onSetNoiseGate={settings.handleSetNoiseGate}
                                    audioGain={settings.audioGain}
                                    onSetAudioGain={settings.handleSetAudioGain}
                                    vadAutoStop={settings.vadAutoStop}
                                    onToggleVadAutoStop={settings.handleSetVadAutoStop}
                                    vadSilenceTimeout={settings.vadSilenceTimeout}
                                    onSetVadSilenceTimeout={settings.handleSetVadSilenceTimeout}
                                    customModels={settings.customModels}
                                    handleSetCustomModel={settings.handleSetCustomModel}
                                />
                            </Suspense>
                        </div>
                    ) : showWelcome ? (
                        <div className="w-full h-full flex flex-col">
                            <Suspense fallback={<div className="w-full h-full" />}>
                                <WelcomeOverlay
                                    onClose={() => setShowWelcome(false)}
                                    appLanguage={lang}
                                    onLanguageToggle={settings.handleLanguageToggle}
                                    initialTab={permsMissing ? 'perms' : undefined}
                                />
                            </Suspense>
                        </div>
                    ) : (
                        <>
                            <HeaderBar
                                compactPill={compactPill}
                                card={card}
                                phase={rec.phase}
                                isRec={rec.isRec}
                                isProc={rec.isProc}
                                isIdle={rec.isIdle}
                                isOverlay={isOverlay}
                                aiStatus={rec.aiStatus}
                                formattingStatus={formattingStatus}
                                lang={lang}
                                sttMode={settings.sttMode}
                                formattingMode={settings.formattingMode}
                                lastActiveFormatting={settings.lastActiveFormatting}
                                showQuickMenu={settings.showQuickMenu}
                                transcriptText={transcriptText}
                                autoPaste={autoPasteResult}
                                scrollRef={scrollRef}
                                onTriggerStart={triggerStart}
                                onTriggerStop={rec.triggerStop}
                                onSetShowQuickMenu={settings.setShowQuickMenu}
                                onSetShowSettings={settings.setShowSettings}
                                onToggleFormatting={settings.handleFormattingModeChange}
                                onToggleSTTMode={settings.toggleSTTMode}
                                onSetPhase={rec.setPhase}
                                onSetProcessing={setProcessing}
                                onSetTranscript={setTranscript}
                            />

                            {card && (
                                <motion.div data-tauri-drag-region initial={{ opacity: 0, y: 5 }} animate={{ opacity: 1, y: 0 }} className="flex-1 flex flex-col min-h-0 gap-3">
                                    {rec.phase === 'editing' ? (
                                        <div className="flex-1 rounded-lg border border-subtle overflow-hidden bg-surface-inset p-4">
                                            <textarea
                                                autoFocus value={transcriptText} onChange={e => setTranscript(e.target.value)}
                                                onKeyDown={(e) => {
                                                    // Plain Enter sends the edited text; Shift+Enter inserts a newline (FE-2)
                                                    if (e.key === 'Enter' && !e.shiftKey) {
                                                        e.preventDefault();
                                                        void rec.handlePaste();
                                                    }
                                                }}
                                                className="w-full h-full bg-transparent text-[13px] text-primary leading-relaxed resize-none focus:outline-none custom-scrollbar" spellCheck={false}
                                            />
                                        </div>
                                    ) : (
                                        <ResultPane
                                            lang={lang}
                                            transcriptText={transcriptText}
                                            failureMessage={failureMessage}
                                            onTextSelection={rec.handleTextSelection}
                                        />
                                    )}

                                    <ActionBar
                                        phase={rec.phase}
                                        lang={lang}
                                        transcriptText={transcriptText}
                                        targetApp={targetApp}
                                        onToggleEdit={() => rec.setPhase(p => p === 'editing' ? 'result' : 'editing')}
                                        onCopy={() => rec.handleCopy()}
                                        onReset={() => { setTranscript(''); rec.setPhase('idle'); }}
                                        onPaste={() => rec.handlePaste()}
                                        onUpdateTarget={() => updateTarget(rec.phase)}
                                    />
                                </motion.div>
                            )}
                        </>
                    )}
                </div>
            )}
        </main>
    );
}
