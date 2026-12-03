'use client';

import React, { useState, useEffect, useMemo, useDeferredValue, useCallback, useRef } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import {
    Search, Trash2, HardDrive, Cpu,
    Zap, Trash, X, Copy,
    ArrowLeft, History, AppWindow, Check, CheckCheck
} from 'lucide-react';
import { motion } from 'framer-motion';
import { DICTIONARY as CONTENT } from '@/components/settings/translations';

interface HistoryEntry {
    id: string;
    timestamp: number;
    final_text: string;
    raw_text: string;
    engine: string;
    target_app: string;
}

interface HistoryCardProps {
    entry: HistoryEntry;
    isConfirmingDelete: boolean;
    isCopied: boolean;
    onSelect: (entry: HistoryEntry) => void;
    onDelete: (id: string, e: React.MouseEvent) => void;
    onCopy: (text: string, id: string, e: React.MouseEvent) => void;
    formattedDate: string;
    unknownAppText: string;
    lang: 'en' | 'ru';
}

const HistoryCard = React.memo(function HistoryCard({
    entry,
    isConfirmingDelete,
    isCopied,
    onSelect,
    onDelete,
    onCopy,
    formattedDate,
    unknownAppText,
    lang,
}: HistoryCardProps) {
    const handleCardClick = () => {
        onSelect(entry);
    };

    const handleCopyClick = (e: React.MouseEvent) => {
        e.stopPropagation();
        onCopy(entry.final_text, entry.id, e);
    };

    const handleDeleteClick = (e: React.MouseEvent) => {
        e.stopPropagation();
        onDelete(entry.id, e);
    };

    return (
        <div
            onClick={handleCardClick}
            className="p-4 rounded-lg border border-subtle bg-sidebar cursor-pointer hover:bg-surface hover:border-accent-ember focus-within:border-accent-ember transition-colors"
        >
            <div className="flex items-center gap-2 mb-1">
                <span className={`rounded-sm bg-panel px-2 py-0.5 text-[10px] leading-[14px] font-bold uppercase ${entry.engine === 'whisper' ? 'text-success-text' : 'text-accent-ember'}`}>
                    {entry.engine}
                </span>
                <span className="min-w-0 truncate font-mono text-xs text-muted" title={formattedDate}>{formattedDate}</span>
                <span className="min-w-0 truncate font-mono text-xs text-muted ml-auto" title={entry.target_app || unknownAppText}>
                    {entry.target_app || unknownAppText}
                </span>
                <div className="flex shrink-0 gap-1">
                    <button
                        onClick={handleCopyClick}
                        className={`size-7 grid place-items-center rounded-sm border transition-colors ${
                            isCopied
                                ? 'bg-emerald-500/20 border-emerald-500/30 text-success-text shadow-sm'
                                : 'bg-surface-hover border-subtle hover:bg-surface-hover text-muted hover:text-primary'
                        }`}
                        title={isCopied ? CONTENT[lang].history.copied : CONTENT[lang].ui.copy}
                    >
                        {isCopied ? <Check size={12} /> : <Copy size={12} />}
                    </button>
                    <button
                        onClick={handleDeleteClick}
                        className={`size-7 grid place-items-center rounded-sm border transition-colors ${
                            isConfirmingDelete
                                ? 'bg-recording border-red-600 text-primary'
                                : 'bg-recording/10 border-red-500/10 hover:bg-recording/20 text-danger-text'
                        }`}
                    >
                        {isConfirmingDelete ? <Check size={12} /> : <Trash size={12} />}
                    </button>
                </div>
            </div>
            <p className="text-sm text-primary line-clamp-2 leading-[22px]">
                {entry.final_text}
            </p>

        </div>
    );
});

export default function HistoryPage() {
    const [entries, setEntries] = useState<HistoryEntry[]>([]);
    const [searchQuery, setSearchQuery] = useState('');
    const deferredSearchQuery = useDeferredValue(searchQuery);
    const [language, setLanguage] = useState<'ru' | 'en'>('ru');
    const [isLoaded, setIsLoaded] = useState(false);
    const [selectedEntry, setSelectedEntry] = useState<HistoryEntry | null>(null);
    const [confirmingDeleteId, setConfirmingDeleteId] = useState<string | null>(null);
    const [isConfirmingClearAll, setIsConfirmingClearAll] = useState(false);
    const [copiedKey, setCopiedKey] = useState<string | null>(null);

    const copyTimerRef = useRef<NodeJS.Timeout | null>(null);
    const deleteTimerRef = useRef<NodeJS.Timeout | null>(null);
    const clearTimerRef = useRef<NodeJS.Timeout | null>(null);

    const loadHistory = useCallback(async () => {
        try {
            const history = await invoke<HistoryEntry[]>('get_history');
            setEntries([...history].reverse());
        } catch (e) {
            console.error('Failed to refresh history:', e);
        }
    }, []);

    useEffect(() => {
        const init = async () => {
            try {
                const savedLang = await invoke<'ru' | 'en'>('get_app_language');
                setLanguage(savedLang);
                await loadHistory();
                setIsLoaded(true);
            } catch (e) {
                console.error('Failed to load history:', e);
                setIsLoaded(true);
            }
        };
        init();

        let unlisten: (() => void) | null = null;
        const setupListener = async () => {
            unlisten = await listen('history-updated', () => {
                loadHistory();
            });
        };
        setupListener();

        return () => {
            if (unlisten) unlisten();
            if (copyTimerRef.current) clearTimeout(copyTimerRef.current);
            if (deleteTimerRef.current) clearTimeout(deleteTimerRef.current);
            if (clearTimerRef.current) clearTimeout(clearTimerRef.current);
        };
    }, [loadHistory]);

    const handleCloseWindow = useCallback(async () => {
        if (typeof window !== 'undefined' && window.__TAURI_INTERNALS__) {
            const { getCurrentWindow } = await import('@tauri-apps/api/window');
            getCurrentWindow().hide();
        }
    }, []);

    // Global keyboard shortcuts (Escape to close details or window)
    useEffect(() => {
        const handleKeyDown = (e: KeyboardEvent) => {
            if (e.key === 'Escape') {
                e.preventDefault();
                if (selectedEntry) {
                    setSelectedEntry(null);
                } else {
                    handleCloseWindow();
                }
            }
        };
        window.addEventListener('keydown', handleKeyDown);
        return () => window.removeEventListener('keydown', handleKeyDown);
    }, [selectedEntry, handleCloseWindow]);

    const C = CONTENT[language].history;

    const filteredEntries = useMemo(() => {
        const query = deferredSearchQuery.trim().toLowerCase();
        if (!query) return entries;
        return entries.filter(e => 
            e.final_text.toLowerCase().includes(query) ||
            e.target_app.toLowerCase().includes(query) ||
            e.engine.toLowerCase().includes(query)
        );
    }, [entries, deferredSearchQuery]);

    const formatDate = useCallback((timestamp: number) => {
        const date = new Date(timestamp * 1000);
        return date.toLocaleString(language === 'ru' ? 'ru-RU' : 'en-US', {
            day: 'numeric',
            month: 'short',
            hour: '2-digit',
            minute: '2-digit'
        });
    }, [language]);

    const handleCopy = useCallback((text: string, key: string) => {
        writeText(text).catch(console.error);
        setCopiedKey(key);
        if (copyTimerRef.current) clearTimeout(copyTimerRef.current);
        copyTimerRef.current = setTimeout(() => {
            setCopiedKey(null);
        }, 1500);
    }, []);

    const handleDelete = useCallback(async (id: string) => {
        if (confirmingDeleteId !== id) {
            setConfirmingDeleteId(id);
            if (deleteTimerRef.current) clearTimeout(deleteTimerRef.current);
            deleteTimerRef.current = setTimeout(() => setConfirmingDeleteId(null), 3000);
            return;
        }
        try {
            setEntries(prev => prev.filter(e => e.id !== id));
            setSelectedEntry(prev => (prev?.id === id ? null : prev));
            setConfirmingDeleteId(null);
            await invoke('delete_history_item', { id });
        } catch (e) {
            console.error('Delete failed:', e);
        }
    }, [confirmingDeleteId]);

    const handleClearAll = useCallback(async () => {
        if (!isConfirmingClearAll) {
            setIsConfirmingClearAll(true);
            if (clearTimerRef.current) clearTimeout(clearTimerRef.current);
            clearTimerRef.current = setTimeout(() => setIsConfirmingClearAll(false), 3000);
            return;
        }
        try {
            setEntries([]);
            setSelectedEntry(null);
            setIsConfirmingClearAll(false);
            await invoke('clear_history');
        } catch (e) {
            console.error('Clear failed:', e);
        }
    }, [isConfirmingClearAll]);

    const handleSelectEntry = useCallback((entry: HistoryEntry) => {
        setSelectedEntry(entry);
    }, []);

    const handleCardCopy = useCallback((text: string, id: string) => {
        handleCopy(text, `card-${id}`);
    }, [handleCopy]);

    const handleCardDelete = useCallback((id: string) => {
        handleDelete(id);
    }, [handleDelete]);

    if (!isLoaded) return <div className="bg-app-bg w-screen h-screen" />;

    const unknownAppText = CONTENT[language].ui.unknownApp;

    return (
        <div className="w-screen h-screen flex flex-col pointer-events-auto overflow-hidden border border-subtle rounded-xl bg-panel p-4 gap-3 text-primary select-none">
            {/* Header */}
            <div data-tauri-drag-region className="flex items-center justify-between gap-2 shrink-0">
                <div className="flex items-center gap-2 min-w-0 pointer-events-none">
                    <History className="text-accent-ember shrink-0" size={16} />
                    <h1 className="text-[15px] font-semibold">{C.title}</h1>
                </div>

                <div className="flex items-center gap-2 shrink-0">
                    <span className="font-mono text-xs text-muted tabular-nums">{C.entriesCount(entries.length)}</span>
                    <button
                        onClick={handleClearAll}
                        className={`min-w-7 h-7 px-1.5 rounded-sm border transition-colors flex items-center justify-center gap-1 ${
                            isConfirmingClearAll 
                            ? 'bg-recording border-red-600 text-primary'
                            : 'bg-surface border-subtle text-muted hover:text-danger-text hover:bg-red-400/10 hover:border-red-400/20'
                        }`}
                        title={C.clearAll}
                    >
                        {isConfirmingClearAll ? <Check size={14} /> : <Trash2 size={14} />}
                        {isConfirmingClearAll && <span className="text-[11px] font-bold uppercase">{language === 'ru' ? 'Уверен?' : 'Sure?'}</span>}
                    </button>
                    <button
                        onClick={handleCloseWindow}
                        aria-label={CONTENT[language].ui.close}
                        className="window-icon"
                    >
                        <X size={14} />
                    </button>
                </div>
            </div>

            {/* Search Bar */}
            <div className="shrink-0">
                <div className="flex items-center gap-2 rounded-md bg-surface-inset border border-subtle px-3 focus-within:border-accent-ember group">
                    <Search className="shrink-0 text-muted group-focus-within:text-accent-ember transition-colors pointer-events-none" size={16} />
                    <input 
                        type="text"
                        placeholder={C.search}
                        value={searchQuery}
                        onChange={(e) => setSearchQuery(e.target.value)}
                        className="min-w-0 w-full h-9 bg-transparent text-sm focus:outline-none placeholder:text-muted select-text"
                    />
                </div>
            </div>

            {/* Main Content */}
            <div className="flex-1 flex min-h-0 relative">
                {/* List Side */}
                {!selectedEntry && <div className="flex-1 min-w-0 overflow-y-auto custom-scrollbar space-y-2">
                    {filteredEntries.length === 0 ? (
                        <div className="flex flex-col items-center justify-center h-full opacity-20 py-20 pointer-events-none">
                            <History size={48} strokeWidth={1} className="mb-4" />
                            <div className="text-[14px] font-bold uppercase tracking-widest">{C.noEntries}</div>
                        </div>
                    ) : (
                        filteredEntries.map((entry) => (
                            <HistoryCard
                                key={entry.id}
                                entry={entry}
                                isConfirmingDelete={confirmingDeleteId === entry.id}
                                isCopied={copiedKey === `card-${entry.id}`}
                                onSelect={handleSelectEntry}
                                onDelete={handleCardDelete}
                                onCopy={handleCardCopy}
                                formattedDate={formatDate(entry.timestamp)}
                                unknownAppText={unknownAppText}
                                lang={language}
                            />
                        ))
                    )}
                </div>}

                {/* Details Side (Slide-over Panel) */}
                    {selectedEntry && (
                        <motion.div
                            initial={{ opacity: 0 }}
                            animate={{ opacity: 1 }}
                            transition={{ duration: 0.12 }}
                            className="min-w-0 flex-1 bg-surface-inset border border-subtle rounded-lg flex flex-col overflow-hidden"
                        >
                            <div className="p-6 border-b border-subtle flex items-center justify-between gap-2">
                                <button onClick={() => setSelectedEntry(null)} className="p-2 rounded-xl bg-surface hover:bg-surface-hover text-muted hover:text-primary transition-all">
                                    <ArrowLeft size={18} />
                                </button>
                                <div className="text-center flex-1 min-w-0">
                                    <div className="text-[11px] font-black uppercase tracking-[0.2em] text-muted">{C.date}</div>
                                    <div className="text-[13px] font-bold truncate">{formatDate(selectedEntry.timestamp)}</div>
                                </div>
                                <div className="flex gap-2">
                                    {selectedEntry.raw_text && selectedEntry.raw_text !== selectedEntry.final_text && (
                                        <button
                                            onClick={() => handleCopy(selectedEntry.raw_text, 'detail-raw')}
                                            className={`flex items-center gap-1.5 px-3 py-2 rounded-xl border transition-all font-black text-[10px] uppercase tracking-wider ${
                                                copiedKey === 'detail-raw'
                                                    ? 'bg-emerald-500/20 border-emerald-500/40 text-success-text'
                                                    : 'bg-surface-hover border-strong text-muted hover:bg-surface-hover hover:text-primary'
                                            }`}
                                            title="Copy raw text"
                                        >
                                            {copiedKey === 'detail-raw' ? <Check size={14} /> : <Copy size={14} />}
                                            <span>{copiedKey === 'detail-raw' ? (C.copiedRaw || 'Copied Raw!') : 'Raw'}</span>
                                        </button>
                                    )}
                                    <button
                                        onClick={() => handleCopy(selectedEntry.final_text, 'detail-final')}
                                        className={`flex items-center gap-1.5 px-4 py-2 rounded-xl border transition-all font-black text-[11px] uppercase tracking-wider ${
                                            copiedKey === 'detail-final'
                                                ? 'bg-emerald-500/20 border-emerald-500/40 text-success-text shadow-lg shadow-emerald-500/10'
                                                : 'bg-accent-ember/10 border-accent-ember/20 text-accent-ember hover:bg-accent-ember hover:text-primary'
                                        }`}
                                    >
                                        {copiedKey === 'detail-final' ? <CheckCheck size={14} /> : <Copy size={14} />}
                                        <span>{copiedKey === 'detail-final' ? (C.copied || 'Copied!') : C.copy}</span>
                                    </button>
                                </div>
                            </div>

                            <div className="flex-1 overflow-y-auto custom-scrollbar p-6 space-y-6 select-text">
                                {/* Metadata grid */}
                                <div className="grid grid-cols-2 gap-3">
                                    <div className="p-4 rounded-lg bg-surface border border-subtle">
                                        <div className="text-[9px] font-black text-muted uppercase tracking-widest mb-1">{C.engine}</div>
                                        <div className="flex items-center gap-2">
                                            {selectedEntry.engine === 'deepgram' ? <Zap size={14} className="text-amber-400" /> : 
                                             selectedEntry.engine === 'whisper' ? <HardDrive size={14} className="text-sky-400" /> :
                                             <Cpu size={14} className="text-success-text" />}
                                            <span className="text-[13px] font-black uppercase">{selectedEntry.engine}</span>
                                        </div>
                                    </div>
                                    <div className="p-4 rounded-lg bg-surface border border-subtle">
                                        <div className="text-[9px] font-black text-muted uppercase tracking-widest mb-1">{C.app}</div>
                                        <div className="flex items-center gap-2 min-w-0">
                                            <AppWindow size={14} className="text-muted shrink-0" />
                                            <span className="text-[13px] font-bold truncate opacity-80">{selectedEntry.target_app || unknownAppText}</span>
                                        </div>
                                    </div>
                                </div>

                                {/* Text content */}
                                <div className="space-y-4">
                                    <div className="space-y-2">
                                        <div className="flex items-center justify-between">
                                            <div className="text-[10px] font-black text-muted uppercase tracking-[0.2em] ml-1">{C.finalText}</div>
                                            {copiedKey === 'detail-final' && (
                                                <span className="text-[10px] font-bold text-success-text uppercase tracking-wider flex items-center gap-1 animate-pulse">
                                                    <Check size={12} /> {C.copied || 'Скопировано!'}
                                                </span>
                                            )}
                                        </div>
                                        <div className="p-5 rounded-lg bg-surface-inset border border-subtle text-[15px] leading-relaxed font-bold text-primary selection:bg-accent-ember/30">
                                            {selectedEntry.final_text}
                                        </div>
                                    </div>

                                    {selectedEntry.raw_text && selectedEntry.raw_text !== selectedEntry.final_text && (
                                        <div className="space-y-2">
                                            <div className="flex items-center justify-between">
                                                <div className="text-[10px] font-black text-muted uppercase tracking-[0.2em] ml-1">{C.rawText}</div>
                                                {copiedKey === 'detail-raw' && (
                                                    <span className="text-[10px] font-bold text-success-text uppercase tracking-wider flex items-center gap-1 animate-pulse">
                                                        <Check size={12} /> {C.copiedRaw || 'Исходник скопирован!'}
                                                    </span>
                                                )}
                                            </div>
                                            <div className="p-5 rounded-lg bg-surface-inset border border-subtle text-[13px] leading-relaxed font-bold text-muted italic selection:bg-accent-ember/30">
                                                {selectedEntry.raw_text}
                                            </div>
                                        </div>
                                    )}
                                </div>
                            </div>

                            <div className="p-6 border-t border-subtle">
                                <button 
                                    onClick={() => handleDelete(selectedEntry.id)}
                                    className="w-full h-12 flex items-center justify-center gap-3 rounded-lg bg-recording/5 hover:bg-recording border border-red-500/20 text-danger-text hover:text-primary transition-all font-black text-[11px] uppercase tracking-[0.2em]"
                                >
                                    <Trash2 size={16} /> {CONTENT[language].ui.reset}
                                </button>
                            </div>
                        </motion.div>
                    )}
            </div>
        </div>
    );
}
