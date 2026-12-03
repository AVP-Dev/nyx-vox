'use client';

import React from 'react';
import { motion, AnimatePresence } from 'framer-motion';
import { Mic, X } from 'lucide-react';
import { invoke } from '@tauri-apps/api/core';
import { QuickMenu } from '@/components/QuickMenu';
import { WaveformVisualizer } from '@/components/WaveformVisualizer';
import { useStore } from '@/store/useStore';
import { splitCommittedAndDraft } from '@/lib/text';
import { DICTIONARY } from '@/components/settings/translations';
import type { Phase, FormattingMode, AppLanguage } from '@/lib/types';

export interface HeaderBarProps {
    compactPill: boolean;
    card: boolean;
    phase: Phase;
    isRec: boolean;
    isProc: boolean;
    isIdle: boolean;
    isOverlay: boolean;
    aiStatus: string;
    formattingStatus: string | null;
    lang: AppLanguage;
    sttMode: string;
    formattingMode: FormattingMode;
    lastActiveFormatting: Exclude<FormattingMode, 'none'>;
    showQuickMenu: boolean;
    transcriptText: string;
    autoPaste: boolean;
    scrollRef: React.RefObject<HTMLDivElement | null>;
    onTriggerStart: () => void;
    onTriggerStop: () => void;
    onSetShowQuickMenu: (v: boolean) => void;
    onSetShowSettings: (v: boolean) => void;
    onToggleFormatting: (mode: FormattingMode) => void;
    onToggleSTTMode: () => void;
    onSetPhase: (phase: Phase) => void;
    onSetProcessing: (v: boolean) => void;
    onSetTranscript: (text: string) => void;
}

export function HeaderBar(props: HeaderBarProps) {
    const {
        compactPill, card, phase, isRec, isProc, isIdle, isOverlay,
        aiStatus, formattingStatus, lang, sttMode,
        formattingMode, lastActiveFormatting,
        showQuickMenu, transcriptText, autoPaste,
        scrollRef,
        onTriggerStart, onTriggerStop, onSetShowQuickMenu,
        onSetShowSettings, onToggleFormatting, onToggleSTTMode,
        onSetPhase, onSetProcessing, onSetTranscript,
    } = props;

    const handleCancel = async () => {
        if (phase === 'recording') {
            try {
                await invoke('stop_recording');
            } catch (err) {
                // ALREADY_IDLE/ALREADY_PROCESSING mean the backend already
                // transitioned — that's fine, we just reset the UI. Other
                // errors should surface so the user isn't left in limbo.
                if (err !== 'ALREADY_IDLE' && err !== 'ALREADY_PROCESSING') {
                    console.error('stop_recording failed during cancel:', err);
                }
            }
        } else if (phase === 'processing') {
            onSetProcessing(false);
        }
        onSetTranscript('');
        onSetPhase('idle');
    };

    const liveStreamPreview = useStore(s => s.liveStreamPreview);

    // Auto-scroll to the latest spoken words
    React.useEffect(() => {
        if (scrollRef.current) {
            scrollRef.current.scrollLeft = scrollRef.current.scrollWidth;
        }
    }, [transcriptText, scrollRef]);

    const labels = DICTIONARY[lang].ui;
    const formattingChangedWords = formattingStatus === 'error:changed';
    const micLabel = isRec ? labels.stopRecording : labels.startRecording;
    const triggerMic = () => void (isRec ? onTriggerStop() : onTriggerStart());

    if (compactPill) {
        const busy = !isIdle && !isRec;
        return (
            <button
                type="button"
                aria-label={busy ? (isProc ? labels.cancelProcessing : labels.close) : micLabel}
                title={busy ? aiStatus || labels.processing : micLabel}
                onClick={busy ? handleCancel : triggerMic}
                onKeyDown={event => {
                    if (isRec && event.key === 'Escape') void handleCancel();
                }}
                className={`w-full h-full rounded-full border-2 grid place-items-center bg-panel text-primary ${isRec ? 'border-recording' : busy ? 'border-accent-blue' : 'border-accent-ember hover:bg-surface'}`}
            >
                {isRec ? <WaveformVisualizer isActive compact sttMode={sttMode} /> : busy
                    ? <span aria-hidden className="flex items-center gap-1 motion-safe:animate-pulse">
                        <span className="size-1 rounded-full bg-accent-blue" />
                        <span className="size-1 rounded-full bg-accent-ember" />
                        <span className="size-1 rounded-full bg-accent-blue" />
                    </span>
                    : <Mic aria-hidden size={16} />}
            </button>
        );
    }

    return (
        <>
        <div data-tauri-drag-region className={`flex items-center gap-2 w-full shrink-0 cursor-default ${card ? 'h-8' : 'h-12 px-2'}`}>
            <button
                type="button"
                aria-label={micLabel}
                disabled={isProc}
                onClick={triggerMic}
                className={isRec ? 'size-8 shrink-0 grid place-items-center rounded-full bg-recording text-primary' : 'window-icon'}
            >
                {isRec ? <span className="w-2.5 h-2.5 bg-primary rounded-xs" /> : <Mic size={16} />}
            </button>

            {/* Center: Status / Live Speech Stream Display */}
            <div data-tauri-drag-region className="flex-1 min-w-0 flex items-center h-full overflow-hidden pointer-events-none">
                    {isRec || isProc || (autoPaste && phase === 'result' && !isOverlay) ? (
                        <motion.div key="rec-lbl" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} className="w-full overflow-hidden flex items-center">
                            <div
                                ref={scrollRef}
                                className="w-full overflow-hidden whitespace-nowrap text-[12px] text-primary font-medium tracking-tight flex items-center"
                            >
                                {isRec ? (
                                    !liveStreamPreview ? (
                                        <div className="w-full flex justify-center items-center">
                                            <WaveformVisualizer isActive={isRec} sttMode={sttMode} />
                                        </div>
                                    ) : transcriptText ? (
                                        (() => {
                                            const { committed, draft } = splitCommittedAndDraft(transcriptText);
                                            return (
                                                <div className="flex items-center gap-1 w-max min-w-full pr-1">
                                                    {committed && <span className="text-primary font-medium">{committed}&nbsp;</span>}
                                                    {draft && <span className="text-muted italic transition-all duration-150">{draft}</span>}
                                                    <span className="inline-block w-1.5 h-3.5 bg-recording rounded-full animate-pulse shrink-0 ml-0.5" />
                                                </div>
                                            );
                                        })()
                                    ) : (
                                        <div className="w-full flex justify-center">
                                            <span className="text-muted text-[11px] font-mono tracking-widest animate-pulse">● ● ●</span>
                                        </div>
                                    )
                                ) : (
                                    <div className="w-full flex justify-center items-center gap-1.5 text-[11px] text-primary font-bold whitespace-nowrap">
                                        <span className="truncate">{aiStatus || labels.processing}</span>
                                        <div className="w-1.5 h-1.5 rounded-full bg-accent-ember animate-pulse shrink-0" />
                                    </div>
                                )}
                            </div>
                        </motion.div>
                    ) : (phase === 'result') ? (
                        <motion.div key="res-lbl" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} className="flex items-center gap-2 min-w-0">
                            <span className="size-2 rounded-full bg-accent-ember shrink-0" />
                            <div className="flex items-center gap-2 min-w-0">
                                <span className="text-xs font-semibold text-primary whitespace-nowrap">{labels.result}</span>
                                {aiStatus && <span role="status" title={aiStatus} className="min-w-0 truncate text-xs text-muted">{aiStatus}</span>}
                                {formattingStatus?.startsWith('error') && (
                                    <motion.div
                                        role={formattingChangedWords ? 'status' : undefined}
                                        aria-label={formattingChangedWords ? labels.formattingChangedWords : undefined}
                                        title={formattingChangedWords ? labels.formattingChangedWords : undefined}
                                        initial={{ opacity: 0 }}
                                        animate={{ opacity: [0.7, 1, 0.7] }}
                                        transition={{ opacity: { duration: 3, repeat: Infinity, ease: "easeInOut" } }}
                                        className="flex items-center gap-1 px-2 py-0.5 rounded-md bg-recording/10 border border-red-500/20 shadow-[0_0_10px_rgba(239,68,68,0.05)] h-[18px]"
                                    >
                                        <span className="text-[9px] font-bold text-danger-text uppercase tracking-wider flex items-center leading-none">
                                            {formattingChangedWords ? labels.formattingSkipped : (
                                                <>
                                                    {labels.aiError}
                                                    <span className="ml-1 opacity-60 font-medium whitespace-nowrap">({formattingStatus.split(':')[1] || 'Err'})</span>
                                                </>
                                            )}
                                        </span>
                                    </motion.div>
                                )}
                            </div>
                        </motion.div>
                    ) : phase === 'editing' ? (
                        <motion.div key="edit-lbl" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} className="flex items-center gap-2">
                            <div className="w-1.5 h-1.5 rounded-full bg-accent-blue shadow-[0_0_8px_rgba(6,182,212,0.4)]" />
                            <span className="text-xs font-semibold text-primary whitespace-nowrap">
                                {labels.editor}
                            </span>
                        </motion.div>
                    ) : null}
            </div>

            {isRec && liveStreamPreview && (
                <span className="shrink-0 rounded-sm bg-surface border border-subtle text-danger-text px-2 py-1 text-[10px] leading-[14px] font-bold uppercase">
                    {labels.live}
                </span>
            )}

            {/* Right: Close Button or NV Logo + Quick Menu Trigger */}
                {!isIdle ? (
                    <button type="button" aria-label={labels.close} onClick={handleCancel} className="window-icon">
                        <X size={14} />
                    </button>
                ) : (
                    <button
                        type="button"
                        aria-label={labels.menu}
                        aria-expanded={showQuickMenu}
                        onClick={() => onSetShowQuickMenu(!showQuickMenu)}
                        className="flex items-center gap-2 px-2 py-1 rounded-full bg-surface hover:bg-surface-hover border border-accent-ember shrink-0"
                    >
                        <span className="text-[10px] font-bold text-accent-ember">NV</span>

                        <AnimatePresence mode="wait">
                            {showQuickMenu ? (
                                <motion.span
                                    key="menu-lbl" initial={{ opacity: 0, scale: 0.95 }} animate={{ opacity: 1, scale: 1 }} exit={{ opacity: 0, scale: 0.95 }}
                                    className="text-[10px] font-black text-accent-ember tracking-[0.1em] whitespace-nowrap uppercase"
                                >
                                    {labels.menu}
                                </motion.span>
                            ) : (
                                <motion.div key="idle-dots" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} className="flex gap-1.5 items-center">
                                    <div className={`w-1.5 h-1.5 rounded-full ${sttMode === 'whisper' ? 'bg-success-text' : 'bg-orange-400'}`} />
                                    <div className={`w-1.5 h-1.5 rounded-full ${formattingMode !== 'none' ? 'bg-accent-blue' : 'bg-strong'}`} />
                                </motion.div>
                            )}
                        </AnimatePresence>
                    </button>
                )}
            </div>

            {/* Quick Menu Popover */}
            <QuickMenu
                isOpen={showQuickMenu && isIdle}
                formattingMode={formattingMode}
                lastActiveFormatting={lastActiveFormatting}
                lang={lang}
                sttMode={sttMode}
                onToggleFormatting={onToggleFormatting}
                onToggleSTTMode={onToggleSTTMode}
                onOpenSettings={() => { onSetShowSettings(true); onSetShowQuickMenu(false); }}
                onClose={() => onSetShowQuickMenu(false)}
            />
        </>
    );
}
