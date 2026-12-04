import React, { ComponentType } from 'react';

export const Toggle = ({ checked, onChange, disabled }: { checked: boolean; onChange: (v: boolean) => void; disabled?: boolean }) => (
    <button
        type="button"
        role="switch"
        aria-checked={checked}
        disabled={disabled}
        onClick={() => onChange(!checked)}
        className={`w-10 h-6 rounded-full transition-all relative shrink-0 ${checked ? 'bg-accent-blue' : 'bg-surface-hover'}`}
    >
        <div className={`absolute top-1 w-4 h-4 rounded-full bg-app-bg transition-all ${checked ? 'left-5' : 'left-1'}`} />
    </button>
);

interface SidebarItemProps {
    id: string;
    active: boolean;
    icon: ComponentType<{ className?: string }>;
    label: string;
    onClick: (id: string) => void;
    color?: string;
}

export const SidebarItem = ({
    id,
    active,
    icon: Icon,
    label,
    onClick,
    color = "text-primary"
}: SidebarItemProps) => (
    <button
        type="button"
        onClick={() => onClick(id)}
        aria-pressed={active}
        aria-label={label}
        className={`flex items-center px-2.5 py-2 w-full min-w-0 overflow-hidden text-left rounded-md border transition-colors ${
            active ? 'bg-surface border-accent-ember text-primary' : 'border-transparent text-muted hover:bg-surface hover:text-primary'
        }`}
    >
        <Icon className={`size-4 shrink-0 ${active ? color : ''}`} />
        <span data-sidebar-label className="ml-2 whitespace-nowrap text-xs font-semibold">{label}</span>
    </button>
);

export const SectionTitle = ({ children }: { children: React.ReactNode }) => (
    <div className="text-[10px] font-bold text-muted uppercase tracking-[0.15em] mb-3 ml-1">
        {children}
    </div>
);

export const Card = ({ children, className = "" }: { children: React.ReactNode; className?: string }) => (
    <div className={`p-4 rounded-lg bg-sidebar border border-subtle ${className}`}>
        {children}
    </div>
);
