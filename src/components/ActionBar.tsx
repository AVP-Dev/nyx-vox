'use client';

import React from 'react';
import { Check, Copy, Send, Pencil, RotateCcw } from 'lucide-react';
import { invoke } from '@tauri-apps/api/core';
import { DICTIONARY as CONTENT } from '@/components/settings/translations';
import type { Phase, AppLanguage, TranslationDict } from '@/lib/types';

const C = CONTENT as unknown as Record<string, TranslationDict>;

export interface ActionBarProps {
    phase: Phase;
    lang: AppLanguage;
    transcriptText: string;
    targetApp: string;
    onToggleEdit: () => void;
    onCopy: () => void;
    onReset: () => void;
    onPaste: () => void;
    onUpdateTarget: () => void;
}

export function ActionBar({
    phase, lang, transcriptText, targetApp,
    onToggleEdit, onCopy, onReset, onPaste, onUpdateTarget,
}: ActionBarProps) {
    return (
        <div className="flex items-center justify-between gap-2 h-9 mt-auto shrink-0">
            <div className="flex items-center gap-1 relative group/target">
                <button
                    onClick={onToggleEdit}
                    className={`size-9 flex items-center justify-center rounded-md border border-subtle bg-surface transition-all ${phase === 'editing' ? 'text-success-text' : 'hover:bg-surface-hover text-muted hover:text-primary'}`}
                    title={C[lang].ui.edit}
                >
                    {phase === 'editing' ? <Check size={14} /> : <Pencil size={14} />}
                </button>

                <button
                    onClick={onCopy}
                    className="size-9 flex items-center justify-center rounded-md border border-subtle bg-surface hover:bg-surface-hover text-muted hover:text-primary transition-all"
                    title={C[lang].ui.copy}
                >
                    <Copy size={14} />
                </button>

                <button
                    onClick={onReset}
                    className="size-9 flex items-center justify-center rounded-md border border-subtle bg-surface hover:bg-recording/10 text-muted hover:text-danger-text transition-all"
                    title={C[lang].ui.reset}
                >
                    <RotateCcw size={15} />
                </button>
            </div>

            <button
                onClick={onPaste}
                onMouseEnter={() => {
                    if (phase === 'result' || phase === 'editing') {
                        invoke('update_target_app').then(() => onUpdateTarget()).catch(console.error);
                    }
                }}
                disabled={!transcriptText}
                className={`h-9 px-4 flex items-center gap-2 rounded-md font-semibold text-xs transition-all shrink-0 max-w-[180px] ${transcriptText ? 'bg-accent-ember text-app-bg hover:brightness-110 active:scale-95' : 'bg-surface text-primary/10 opacity-50 cursor-not-allowed'}`}
            >
                <Send size={12} strokeWidth={3} className="shrink-0" />
                <span className="truncate">
                    {targetApp
                        ? `${C[lang].ui.toApp} ${targetApp}`
                        : C[lang].ui.paste}
                </span>
            </button>
        </div>
    );
}
