"use client";

import { useEffect, useRef } from 'react';
import { listen } from '@tauri-apps/api/event';

const COMPACT_BARS = [
    [6, 'bg-accent-ember'], [12, 'bg-recording'], [16, 'bg-recording'],
    [12, 'bg-recording'], [6, 'bg-accent-ember'],
] as const;
const STANDARD_BARS = [
    [8, 'bg-muted'], [12, 'bg-accent-ember'], [20, 'bg-recording'],
    [16, 'bg-accent-ember'], [20, 'bg-recording'], [12, 'bg-accent-ember'], [8, 'bg-muted'],
] as const;

const QUIET_HEIGHT = 2;
const DISPLAY_NOISE_FLOOR = 0.003;
const DISPLAY_PEAK = 0.025;
const LEVEL_TIMEOUT_MS = 180;

export function WaveformVisualizer({ isActive, compact = false, sttMode }: {
    isActive: boolean;
    compact?: boolean;
    sttMode: string;
}) {
    const bars = compact ? COMPACT_BARS : STANDARD_BARS;
    const waveRef = useRef<HTMLDivElement>(null);

    useEffect(() => {
        const wave = waveRef.current;
        if (!isActive || !wave) return;

        let mounted = true;
        let resetTimer: ReturnType<typeof setTimeout>;
        let unlisten: (() => void) | undefined;
        const showLevel = (level: number) => wave.style.setProperty('--wave-level', String(level));

        listen<number>('audio-level', ({ payload }) => {
            if (!mounted) return;
            // Whisper sends RMS directly. Cloud meters send RMS scaled by ten.
            const rms = Number.isFinite(payload) ? payload / (sttMode === 'whisper' ? 1 : 10) : 0;
            const level = Math.max(0, Math.min(1, (rms - DISPLAY_NOISE_FLOOR) / (DISPLAY_PEAK - DISPLAY_NOISE_FLOOR)));
            showLevel(level);
            clearTimeout(resetTimer);
            if (level > 0) resetTimer = setTimeout(() => showLevel(0), LEVEL_TIMEOUT_MS);
        }).then(dispose => {
            if (mounted) unlisten = dispose;
            else dispose();
        }).catch(error => console.error('[WaveformVisualizer] audio-level listener:', error));

        return () => {
            mounted = false;
            clearTimeout(resetTimer);
            wave.style.removeProperty('--wave-level');
            unlisten?.();
        };
    }, [isActive, sttMode]);

    return (
        <div ref={waveRef} aria-hidden="true" data-waveform className={`flex items-center justify-center ${compact ? 'h-4 gap-0.5' : 'h-5 gap-1'}`}>
            {bars.map(([height, color], index) => (
                <span
                    key={index}
                    className={`rounded-full motion-safe:transition-transform motion-safe:duration-75 ${compact ? 'w-0.5' : 'w-1'} ${color}`}
                    style={{
                        height,
                        transform: `scaleY(calc((${QUIET_HEIGHT} + var(--wave-level, 0) * ${height - QUIET_HEIGHT}) / ${height}))`,
                    }}
                />
            ))}
        </div>
    );
}
