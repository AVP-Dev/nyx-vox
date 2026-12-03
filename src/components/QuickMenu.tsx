'use client';

import React from 'react';
import { motion } from 'framer-motion';
import { Settings2, Mic, Zap, History } from 'lucide-react';
import { invoke } from '@tauri-apps/api/core';
import { DICTIONARY as CONTENT } from '@/components/settings/translations';
import type { FormattingMode, AppLanguage, TranslationDict } from '@/lib/types';

const C = CONTENT as unknown as Record<string, TranslationDict>;

export interface QuickMenuProps {
    isOpen: boolean;
    formattingMode: FormattingMode;
    lastActiveFormatting: Exclude<FormattingMode, 'none'>;
    lang: AppLanguage;
    sttMode: string;
    onToggleFormatting: (mode: FormattingMode) => void;
    onToggleSTTMode: () => void;
    onOpenSettings: () => void;
    onClose: () => void;
}

export function QuickMenu({
    isOpen,
    formattingMode,
    lastActiveFormatting,
    lang,
    sttMode,
    onToggleFormatting,
    onToggleSTTMode,
    onOpenSettings,
    onClose,
}: QuickMenuProps) {
    if (!isOpen) return null;

    return (
        <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            transition={{ duration: 0.12 }}
            className="flex flex-col gap-1 px-2 pb-2 min-h-0 overflow-y-auto custom-scrollbar"
        >
                    <button
                        onClick={() => {
                            const next = formattingMode === 'none' ? lastActiveFormatting : 'none';
                            onToggleFormatting(next);
                        }}
                        className={`flex items-center justify-between px-3 py-2 rounded-md border transition-colors ${formattingMode !== 'none' ? 'bg-surface text-primary border-subtle' : 'border-transparent hover:bg-surface text-primary'}`}
                    >
                        <div className="flex items-center gap-2">
                            <Zap size={14} className={formattingMode !== 'none' ? 'animate-pulse' : ''} />
                            <span className="text-xs font-semibold">{C[lang].ui.aiRefine}</span>
                        </div>
                        <div className={`w-7 h-4 rounded-full relative transition-colors ${formattingMode !== 'none' ? 'bg-accent-blue' : 'bg-surface-hover'}`}>
                            <motion.div animate={{ x: formattingMode !== 'none' ? 12 : 2 }} className="absolute top-0.5 size-3 bg-app-bg rounded-full" />
                        </div>
                    </button>

                    <button
                        onClick={onToggleSTTMode}
                        className="flex items-center justify-between px-3 py-2 rounded-md text-primary hover:bg-surface transition-colors"
                    >
                        <div className="flex items-center gap-2">
                            <Mic size={14} />
                            <span className="text-xs font-semibold">{C[lang].ui.engine}</span>
                        </div>
                        <span className="font-mono text-xs text-accent-ember">
                            {sttMode === 'deepgram' ? CONTENT[lang].ui.cloud : sttMode === 'whisper' ? CONTENT[lang].ui.local : sttMode.toUpperCase()}
                        </span>
                    </button>

                    <div className="h-px bg-subtle my-1" />

                    <button
                        onClick={() => {
                            invoke('open_history_window').catch(console.error);
                            onClose();
                        }}
                        className="flex items-center gap-2 px-3 py-2 rounded-md hover:bg-surface text-muted hover:text-primary transition-all"
                    >
                        <History size={14} />
                        <span className="text-xs font-semibold">{C[lang].history.openHistory}</span>
                    </button>

                    <button
                        onClick={onOpenSettings}
                        className="flex items-center gap-2 px-3 py-2 rounded-md hover:bg-surface text-muted hover:text-primary transition-all"
                    >
                        <Settings2 size={14} />
                        <span className="text-xs font-semibold">{C[lang].ui.settings}</span>
                    </button>
        </motion.div>
    );
}
