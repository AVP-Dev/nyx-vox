'use client';

import React from 'react';
import { DICTIONARY } from '@/components/settings/translations';
import type { AppLanguage } from '@/lib/types';

export interface ResultPaneProps {
    lang: AppLanguage;
    transcriptText: string;
    onTextSelection: () => void;
}

export function ResultPane({ lang, transcriptText, onTextSelection }: ResultPaneProps) {
    return (
        <div
            key="result-pane"
            data-result-pane
            className="flex-1 min-h-0 flex flex-col p-4 overflow-hidden rounded-lg border border-subtle bg-surface-inset text-left items-start pointer-events-auto"
        >
            <div
                onMouseUp={onTextSelection}
                onKeyUp={onTextSelection}
                className="flex-1 w-full overflow-y-auto custom-scrollbar select-text result-text text-sm text-primary leading-[22px] font-normal pointer-events-auto"
                style={{ userSelect: 'text', WebkitUserSelect: 'text', cursor: 'text', display: 'block' }}
            >
                <span className="block whitespace-pre-wrap break-words" style={{ userSelect: 'text', WebkitUserSelect: 'text' }}>
                    {transcriptText || (
                        <span className="text-muted italic">
                            {DICTIONARY[lang].ui.noTranscript}
                        </span>
                    )}
                </span>
            </div>
        </div>
    );
}
