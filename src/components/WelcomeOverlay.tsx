'use client';

import React, { useState, useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { ShieldCheck, Zap, Mic2, Accessibility, BookOpen, AlertTriangle, ShieldAlert, Check, X, Info, Keyboard, UserCircle, Globe, ChevronRight } from 'lucide-react';
import { motion, AnimatePresence } from 'framer-motion';
import Image from 'next/image';
import { DICTIONARY as CONTENT } from './settings/translations';
import { APP_VERSION } from '@/constants/version';
import { CREATOR_INFO, PROJECT_LINKS, APP_DESCRIPTION, MISSION, FUTURE_ITEMS } from '@/constants/appInfo';

type Tab = 'welcome' | 'perms' | 'help' | 'quarantine' | 'about';

interface WelcomeOverlayProps {
    onClose: () => void;
    appLanguage: 'ru' | 'en';
    onLanguageToggle: () => void;
    initialTab?: Tab;
}

export function WelcomeOverlay({ onClose, appLanguage, onLanguageToggle, initialTab }: WelcomeOverlayProps) {
    const [tab, setTab] = useState<Tab>(initialTab ?? 'welcome');
    const [welcomeDoNotShowAgain, setWelcomeDoNotShowAgain] = useState(false);
    const [accGranted, setAccGranted] = useState<boolean | null>(null);
    const [micGranted, setMicGranted] = useState<boolean | null>(null);
    const autoPrompted = React.useRef(false);

    const [platform, setPlatform] = useState<string>('macos');

    useEffect(() => {
        invoke<string>('get_platform').then(setPlatform).catch(() => {});
    }, []);

    useEffect(() => {
        if (tab === 'perms' && !autoPrompted.current) {
            autoPrompted.current = true;
            invoke('request_permissions_auto').catch(console.error);
        }
    }, [tab]);

    // Focus back when granted
    useEffect(() => {
        if (micGranted === true || accGranted === true) {
            getCurrentWindow().show().then(() => {
                getCurrentWindow().setFocus();
            });
        }
    }, [micGranted, accGranted]);

    useEffect(() => {
        const checkPerms = async () => {
            try {
                const acc = await invoke<boolean>('check_accessibility');
                setAccGranted(acc);
                const mic = await invoke<boolean>('check_microphone_permission');
                setMicGranted(mic);
            } catch (e) {
                console.error(e);
            }
        };

        checkPerms();
        const onFocus = async () => {
            if (typeof window !== 'undefined' && window.__TAURI_INTERNALS__) {
                const { listen } = await import('@tauri-apps/api/event');
                const unlisten = await listen('tauri://focus', () => checkPerms());
                return unlisten;
            }
        };
        let unlistenFn: (() => void) | null = null;
        onFocus().then(fn => { if (fn) unlistenFn = fn; });
        return () => { if (unlistenFn) unlistenFn(); };
    }, []);

    const C = CONTENT[appLanguage];

    const handleExit = async () => {
        try {
            await invoke('set_welcome_seen', { version: APP_VERSION, seen: welcomeDoNotShowAgain });
            onClose();
        } catch (e) {
            console.error('Failed to mark welcome as seen:', e);
            onClose();
        }
    };

    const baseTabs: { id: Tab; icon: React.ReactNode; label: string }[] = [
        { id: 'welcome', icon: <Info className="w-[12px] h-[12px]" />, label: appLanguage === 'ru' ? 'Старт' : 'Home' },
        { id: 'perms', icon: <ShieldCheck className="w-[12px] h-[12px]" />, label: appLanguage === 'ru' ? 'Права' : 'Privacy' },
        { id: 'help', icon: <BookOpen className="w-[12px] h-[12px]" />, label: appLanguage === 'ru' ? 'FAQ' : 'FAQ' },
        { id: 'about', icon: <UserCircle className="w-[12px] h-[12px]" />, label: appLanguage === 'ru' ? 'Автор' : 'About' },
    ];
    if (platform === 'macos') {
        baseTabs.push({ id: 'quarantine', icon: <AlertTriangle className="w-[12px] h-[12px]" />, label: appLanguage === 'ru' ? 'Фикс' : 'Fix' });
    }
    const tabs = baseTabs;

    return (
        <div className="w-full h-full flex flex-col pointer-events-auto overflow-hidden bg-panel border border-subtle rounded-xl p-6 gap-4">

            {/* HEADER */}
            <div data-tauri-drag-region className="flex items-center justify-between gap-2 shrink-0">
                <div className="flex gap-0.5 p-1 bg-surface-inset rounded-md border border-subtle">
                    {tabs.map(t => (
                        <button
                            key={t.id}
                            onClick={() => setTab(t.id)}
                            className={`flex items-center gap-1.5 px-3 py-1 rounded-sm text-xs font-semibold transition-all whitespace-nowrap ${tab === t.id
                                ? 'bg-surface-hover text-primary'
                                : 'text-muted hover:text-muted hover:bg-surface'
                                }`}
                        >
                            {t.icon}
                            {t.label}
                        </button>
                    ))}
                </div>
                <button
                    onClick={handleExit}
                    className="window-icon"
                >
                    <X size={14} strokeWidth={3} />
                </button>
            </div>

            {/* CONTENT */}
            <div className="flex-1 min-h-0 overflow-y-auto custom-scrollbar rounded-lg bg-surface-inset border border-subtle p-4">
                <AnimatePresence mode="wait">
                    {tab === 'welcome' && (
                        <motion.div
                            key="welcome"
                            initial={{ opacity: 0, scale: 0.98 }}
                            animate={{ opacity: 1, scale: 1 }}
                            exit={{ opacity: 0, scale: 0.98 }}
                            className="flex flex-col items-center justify-center min-h-full text-center gap-3"
                        >
                            <div className="size-12 rounded-xl bg-surface border border-accent-ember grid place-items-center">
                                <Image src="/logo.png" alt="Logo" width={36} height={36} className="object-contain" />
                            </div>

                            <h1 className="font-display text-xl leading-[26px] text-primary">
                                {C.welcome.title}
                            </h1>

                            <p className="text-xs leading-[18px] text-muted max-w-sm">
                                {C.welcome.subtitle}
                            </p>

                            <div className="w-full max-w-[340px] p-3 rounded-md bg-panel border border-subtle space-y-2">
                                <div className="text-[8px] font-black text-muted uppercase tracking-[0.4em] text-center mb-0.5">Production Release v{APP_VERSION}</div>
                                <div className="flex flex-col gap-3 mx-auto w-fit">
                                    {[
                                        { icon: <Zap size={12} />, label: appLanguage === 'ru' ? 'Мгновенная скорость (Groq/Deepgram)' : 'Instant Speed (Groq/Deepgram)', color: 'text-accent-ember' },
                                        { icon: <ShieldCheck size={12} />, label: appLanguage === 'ru' ? 'Приватная безопасная архитектура' : 'Secure Privacy Architecture', color: 'text-emerald-500' },
                                        { icon: <Keyboard size={12} />, label: platform === 'windows' ? (appLanguage === 'ru' ? 'Ctrl + Space — Старт / Стоп / Вставка' : 'Ctrl + Space — Start / Stop / Paste') : (appLanguage === 'ru' ? '⌥ + Space — Старт / Стоп / Вставка' : '⌥ + Space — Start / Stop / Paste'), color: 'text-blue-500' }
                                    ].map((item, idx) => (
                                        <div key={idx} className="flex items-center gap-3 text-[12px] font-bold text-muted">
                                            <div className={`${item.color} opacity-90 drop-shadow-md`}>{item.icon}</div>
                                            <span className="tracking-tight">{item.label}</span>
                                        </div>
                                    ))}
                                </div>
                            </div>
                        </motion.div>
                    )}

                    {tab === 'perms' && (
                        <motion.div
                            key="perms"
                            initial={{ opacity: 0, y: 10 }}
                            animate={{ opacity: 1, y: 0 }}
                            className="pt-2 space-y-2.5 max-w-[380px] mx-auto"
                        >
                            <div className="text-[9px] font-black text-muted uppercase tracking-[0.3em] ml-2 mb-2">{C.welcome.permTitle}</div>
                            {[
                                ...(platform !== 'windows' ? [{
                                    icon: <Accessibility className="text-accent-ember" size={17} />,
                                    title: C.welcome.permAccess,
                                    desc: C.welcome.permAccessDesc,
                                    cmd: 'open_accessibility_settings',
                                    granted: accGranted
                                }] : []),
                                {
                                    icon: <Mic2 className="text-success-text" size={17} />,
                                    title: C.welcome.permMic,
                                    desc: C.welcome.permMicDesc,
                                    cmd: 'open_microphone_settings',
                                    granted: micGranted
                                }
                            ].map((p, i) => (
                                <div key={i} className={`flex items-center gap-4 p-4 rounded-xl bg-surface border transition-all group ${p.granted ? 'border-green-500/50 hover:bg-green-500/5' : 'border-subtle hover:bg-surface-hover'}`}>
                                    <div className="w-10 h-10 rounded-lg bg-surface flex items-center justify-center shrink-0 border border-subtle group-hover:border-strong">
                                        {p.granted ? <Check className="text-green-500" size={17} strokeWidth={3} /> : p.icon}
                                    </div>
                                    <div className="flex-1 min-w-0 py-0.5">
                                        <div className="text-[13px] font-black text-primary leading-tight">{p.title}</div>
                                        <div className="text-[11px] text-muted leading-snug mt-1 font-bold italic line-clamp-2">{p.desc}</div>
                                    </div>
                                    <div className="flex flex-col items-center gap-2 shrink-0 min-w-[70px]">
                                        <button
                                            onClick={() => invoke(p.cmd)}
                                            className={`h-7 px-4 rounded-lg text-[9px] font-black transition-all border uppercase tracking-[0.1em] ${p.granted ? 'bg-green-500/10 text-green-500 border-green-500/20' : 'bg-accent-ember text-primary border-accent-ember shadow-[0_2px_8px_rgba(234,88,12,0.3)] active:scale-95'}`}
                                        >
                                            {p.granted ? (appLanguage === 'ru' ? 'OK' : 'OK') : (appLanguage === 'ru' ? 'ВКЛ' : 'ON')}
                                        </button>
                                        
                                        {p.cmd === 'open_accessibility_settings' && (
                                            <button
                                                onClick={async () => {
                                                    await invoke('reset_accessibility_permissions');
                                                    alert(C.settings.accessibilityResetAlert);
                                                }}
                                                className="text-[8px] font-black text-danger-text/60 hover:text-danger-text transition-colors uppercase tracking-[0.15em] border-b border-red-500/20 hover:border-red-500/50 pb-0.5"
                                            >
                                                {appLanguage === 'ru' ? 'СБРОСИТЬ' : 'RESET'}
                                            </button>
                                        )}
                                    </div>
                                </div>
                            ))}
                        </motion.div>
                    )}

                    {tab === 'help' && (
                        <motion.div
                            key="help"
                            initial={{ opacity: 0, y: 10 }}
                            animate={{ opacity: 1, y: 0 }}
                            className="pt-2 space-y-4 max-w-[380px] mx-auto"
                        >
                            <div className="text-[9px] font-black text-muted uppercase tracking-[0.3em] ml-1 mb-2">Technical Guide / FAQ</div>
                            {[
                                { q: C.settings.faqQ1, a: C.settings.faqA1 },
                                { q: C.settings.faqQ2, a: C.settings.faqA2 },
                                { q: C.settings.faqQ3, a: C.settings.faqA3 },
                                { q: C.welcome.faqQ4, a: C.welcome.faqA4 },
                            ].filter(f => f.q).map((f, i) => (
                                <div key={i} className="space-y-2">
                                    <div className="text-[11px] font-black text-muted uppercase tracking-wider ml-1">{f.q}</div>
                                    <div className="p-4 rounded-xl bg-surface border border-subtle text-[12px] text-muted leading-relaxed font-bold italic opacity-80 hover:opacity-100 transition-opacity">
                                        {f.a}
                                    </div>
                                </div>
                            ))}
                        </motion.div>
                    )}

                    {tab === 'about' && (
                        <motion.div
                            key="about"
                            initial={{ opacity: 0, y: 10 }}
                            animate={{ opacity: 1, y: 0 }}
                            className="pt-2 space-y-4 max-w-[380px] mx-auto pb-4"
                        >
                            <div className="text-[9px] font-black text-muted uppercase tracking-[0.3em] ml-1 mb-2">{C.about.title}</div>
                            <div className="flex items-center gap-4 px-1">
                                <div className="w-[60px] h-[60px] rounded-lg border border-subtle flex items-center justify-center shadow-window overflow-hidden shrink-0 relative bg-surface">
                                    <Image src="/logo.png" alt="NYX Vox" width={48} height={48} className="object-cover opacity-80" />
                                </div>
                                <div>
                                    <div className="flex items-baseline gap-2">
                                        <span className="text-[20px] font-bold text-primary tracking-tight">{C.about.app}</span>
                                        <span className="text-[12px] text-muted font-mono">v{APP_VERSION}</span>
                                    </div>
                                    <div className="text-[12px] text-muted mt-0.5 leading-relaxed font-medium">{APP_DESCRIPTION[appLanguage]}</div>
                                </div>
                            </div>

                            <div className="p-4 rounded-lg bg-surface border border-subtle space-y-2.5">
                                <div className="text-[10px] font-bold text-muted uppercase tracking-widest leading-none">
                                    {appLanguage === 'ru' ? 'Ресурсы проекта' : 'Project Resources'}
                                </div>
                                <div className="grid grid-cols-2 gap-2">
                                    {PROJECT_LINKS.map((link, i) => (
                                        <a
                                            key={i}
                                            href={link.href}
                                            target="_blank"
                                            rel="noopener noreferrer"
                                            className="flex items-center gap-2 p-2 rounded-xl bg-surface border border-subtle hover:bg-surface-hover hover:border-strong transition-all group"
                                            onClick={(e) => {
                                                e.preventDefault();
                                                invoke('open_url', { url: link.href }).catch(() => window.open(link.href, '_blank'));
                                            }}
                                        >
                                            <div className={`text-muted ${link.color} transition-colors shrink-0`}>
                                                {link.icon}
                                            </div>
                                            <span className="text-[10px] font-bold text-primary group-hover:text-primary truncate">
                                                {appLanguage === 'ru' ? link.title : link.titleEn}
                                            </span>
                                        </a>
                                    ))}
                                </div>
                            </div>

                            <div className="p-4 rounded-lg bg-surface border border-subtle space-y-3">
                                <div className="text-[11px] font-bold text-muted uppercase tracking-widest leading-none">{C.about.author}</div>
                                <div>
                                    <div className="text-[15px] font-bold text-primary tracking-tight">{CREATOR_INFO.name}</div>
                                    <div className="text-[11px] text-muted font-mono mt-0.5 leading-none">{CREATOR_INFO.role}</div>
                                </div>
                                <div className="flex items-center gap-2 pt-1 flex-wrap">
                                    {CREATOR_INFO.links.map((s, i) => (
                                        <a 
                                            key={i} 
                                            href={s.href} 
                                            target="_blank" 
                                            rel="noopener noreferrer"
                                            title={s.title}
                                            className={`w-9 h-9 flex items-center justify-center rounded-xl bg-surface border border-subtle text-muted transition-all duration-200 ${s.color} hover:bg-surface-hover`}
                                            onClick={(e) => {
                                                e.preventDefault();
                                                invoke('open_url', { url: s.href }).catch(() => window.open(s.href, '_blank'));
                                            }}
                                        >
                                            {s.icon}
                                        </a>
                                    ))}
                                </div>
                            </div>

                            <div className="p-4 rounded-lg bg-surface border border-subtle">
                                <div className="text-[11px] font-bold text-muted uppercase tracking-widest mb-2">{C.about.mission}</div>
                                <div className="text-[13px] text-primary italic leading-relaxed font-medium">&ldquo;{MISSION[appLanguage]}&rdquo;</div>
                            </div>

                            <div className="p-4 rounded-lg bg-surface border border-subtle">
                                <div className="text-[11px] font-bold text-muted uppercase tracking-widest mb-3">{C.about.future}</div>
                                <div className="space-y-1.5">
                                    {FUTURE_ITEMS[appLanguage].map((item, i) => (
                                        <div key={i} className="flex items-center gap-2 text-[12px] text-muted font-bold italic">
                                            <ChevronRight className="w-3 h-3 text-muted shrink-0" />
                                            {item}
                                        </div>
                                    ))}
                                </div>
                            </div>
                        </motion.div>
                    )}

                    {tab === 'quarantine' && (
                        <motion.div
                            key="quarantine"
                            initial={{ opacity: 0, y: 10 }}
                            animate={{ opacity: 1, y: 0 }}
                            className="pt-2 space-y-4 max-w-[380px] mx-auto pb-4"
                        >
                            <div className="text-[9px] font-black text-muted uppercase tracking-[0.3em] ml-1 mb-2">{C.welcome.troubleshootTitle}</div>
                            <div className="p-5 rounded-lg bg-recording/5 border border-red-500/20 space-y-4">
                                <div className="flex items-center gap-3">
                                    <div className="w-10 h-10 rounded-xl bg-recording/10 flex items-center justify-center border border-red-500/20">
                                        <ShieldAlert className="text-danger-text" size={20} />
                                    </div>
                                    <div className="text-[14px] font-black text-primary uppercase tracking-wider">{C.welcome.fixQuarantine}</div>
                                </div>
                                <p className="text-[12px] text-muted leading-relaxed font-bold italic">
                                    {C.welcome.fixQuarantineDesc}
                                </p>
                                <button
                                    onClick={() => invoke('fix_quarantine').catch(console.error)}
                                    className="w-full py-3 rounded-xl bg-surface hover:bg-surface-hover text-primary font-black text-[11px] uppercase tracking-[0.2em] border border-subtle transition-all active:scale-95"
                                >
                                    {C.welcome.fixBtn}
                                </button>
                            </div>
                            <div className="p-5 rounded-lg bg-surface border border-subtle space-y-3">
                                <div className="text-[11px] font-black text-muted uppercase tracking-widest">{C.welcome.updateWarningTitle}</div>
                                <p className="text-[12px] text-muted leading-relaxed font-bold italic">{C.welcome.updateWarning}</p>
                            </div>
                        </motion.div>
                    )}
                </AnimatePresence>
            </div>

            {/* FOOTER */}
            <footer className="shrink-0 flex items-center justify-between gap-3">
                <div className="flex min-w-0 items-center gap-3">
                    <label className="flex items-center gap-2.5 cursor-pointer group">
                        <input
                            type="checkbox"
                            className="sr-only"
                            checked={welcomeDoNotShowAgain}
                            onChange={(e) => setWelcomeDoNotShowAgain(e.target.checked)}
                        />
                        <div className={`w-4 h-4 border-2 rounded-md transition-all flex items-center justify-center ${welcomeDoNotShowAgain ? 'bg-accent-ember border-accent-ember' : 'bg-surface border-strong group-hover:border-white/40'}`}>
                            {welcomeDoNotShowAgain && <Check className="w-3 h-3 text-primary" strokeWidth={5} />}
                        </div>
                        <span className="text-xs text-muted">
                            {C.welcome.dontShow}
                        </span>
                    </label>

                    <div className="w-[1px] h-3 bg-surface-hover" />

                    <button
                        onClick={onLanguageToggle}
                        className="flex items-center gap-1.5 px-2 py-1 rounded-md bg-surface hover:bg-surface-hover transition-all border border-subtle"
                    >
                        <Globe className="w-3 h-3 text-muted" />
                        <span className="text-[9px] font-black text-muted uppercase tracking-widest">{appLanguage}</span>
                    </button>
                </div>

                <button
                    onClick={handleExit}
                    className="h-9 px-4 rounded-md bg-accent-ember hover:brightness-110 active:scale-[0.98] transition-colors text-app-bg font-semibold text-xs flex items-center justify-center gap-2 shrink-0"
                >
                    <span>{C.welcome.startBtn}</span>
                    <Zap className="w-3.5 h-3.5" fill="currentColor" />
                </button>
            </footer>
        </div>
    );
}
