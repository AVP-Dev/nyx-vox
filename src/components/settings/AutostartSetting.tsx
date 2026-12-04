import { invoke } from '@tauri-apps/api/core';
import { useEffect, useId, useState } from 'react';
import { Toggle } from './Common';

interface AutostartSettingProps {
    label: string;
    description: string;
    errorMessage: string;
}

export function AutostartSetting({ label, description, errorMessage }: AutostartSettingProps) {
    const descriptionId = useId();
    const [enabled, setEnabled] = useState<boolean | null>(null);
    const [saving, setSaving] = useState(false);
    const [error, setError] = useState<string | null>(null);

    useEffect(() => {
        let active = true;
        invoke<boolean>('get_autostart').then(
            (value) => { if (active) setEnabled(value); },
            (reason) => { if (active) setError(String(reason)); },
        );
        return () => { active = false; };
    }, []);

    const update = async (value: boolean) => {
        setSaving(true);
        setError(null);
        try {
            await invoke('set_autostart', { enabled: value });
            setEnabled(value);
        } catch (reason) {
            setError(String(reason));
        } finally {
            setSaving(false);
        }
    };

    return (
        <div className="p-3.5 rounded-xl bg-sidebar border border-subtle">
            <label className="flex items-center justify-between gap-3">
                <span>
                    <span className="block text-[13px] font-semibold text-primary">{label}</span>
                    <span id={descriptionId} className="block text-[11px] text-muted mt-0.5">{description}</span>
                </span>
                <Toggle checked={enabled ?? true} onChange={update} disabled={enabled === null || saving} />
            </label>
            {error !== null && <p role="alert" className="mt-2 text-[11px] text-red-500">{errorMessage} {error}</p>}
        </div>
    );
}
