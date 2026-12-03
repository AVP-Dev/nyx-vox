import { act, render } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { listen } from '@tauri-apps/api/event';
import { WaveformVisualizer } from './WaveformVisualizer';

vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn() }));

afterEach(() => {
    vi.useRealTimers();
    vi.resetAllMocks();
});

it.each([
    { sttMode: 'whisper', compact: true, quiet: 0.004, speech: 0.045 },
    { sttMode: 'groq', compact: false, quiet: 0.04, speech: 0.45 },
])('flattens quiet bars and raises them with the $sttMode sound level', ({ sttMode, compact, quiet, speech }) => {
    vi.useFakeTimers();
    const dispose = vi.fn();
    vi.mocked(listen).mockResolvedValue(dispose);
    const { container, unmount } = render(<WaveformVisualizer isActive compact={compact} sttMode={sttMode} />);
    const wave = container.querySelector<HTMLElement>('[data-waveform]')!;
    const bars = Array.from(wave.children) as HTMLElement[];
    expect(bars).toHaveLength(compact ? 5 : 7);
    expect(bars.every(bar => bar.style.transform.includes('var(--wave-level, 0)'))).toBe(true);
    const handler = vi.mocked(listen).mock.calls[0][1];
    const sample = (payload: number) => act(() => handler({ event: 'audio-level', id: 1, payload }));

    sample(quiet);
    expect(wave.style.getPropertyValue('--wave-level')).toBe('0');
    sample(speech);
    expect(Number(wave.style.getPropertyValue('--wave-level'))).toBeGreaterThan(0.65);
    sample(quiet);
    expect(wave.style.getPropertyValue('--wave-level')).toBe('0');
    sample(speech);
    act(() => { vi.advanceTimersByTime(180); });
    expect(wave.style.getPropertyValue('--wave-level')).toBe('0');
    unmount();
});
