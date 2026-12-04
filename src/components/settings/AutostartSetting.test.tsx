import '@testing-library/jest-dom/vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { invoke } from '@tauri-apps/api/core';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { AutostartSetting } from './AutostartSetting';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

const invokeMock = vi.mocked(invoke);
const props = {
    label: 'Autostart',
    description: 'Launch the app when signing in',
    errorMessage: 'Could not configure autostart.',
};

function renderSetting() {
    render(<AutostartSetting {...props} />);
    return screen.getByRole('switch');
}

describe('AutostartSetting', () => {
    beforeEach(() => {
        invokeMock.mockReset();
    });

    it('loads the enabled default and sends the disabled preference', async () => {
        invokeMock.mockResolvedValueOnce(true).mockResolvedValueOnce(undefined);
        const checkbox = renderSetting();

        await waitFor(() => expect(checkbox).toBeEnabled());
        expect(checkbox).toBeChecked();
        fireEvent.click(checkbox);

        expect(invokeMock).toHaveBeenNthCalledWith(1, 'get_autostart');
        expect(invokeMock).toHaveBeenNthCalledWith(2, 'set_autostart', { enabled: false });
        await waitFor(() => expect(checkbox).not.toBeChecked());
    });

    it('shows a saved disabled preference and preserves it when enabling fails', async () => {
        invokeMock.mockResolvedValueOnce(false).mockRejectedValueOnce('Registration failed');
        const checkbox = renderSetting();

        await waitFor(() => expect(checkbox).toBeEnabled());
        expect(checkbox).not.toBeChecked();
        fireEvent.click(checkbox);

        expect(invokeMock).toHaveBeenLastCalledWith('set_autostart', { enabled: true });
        expect(await screen.findByRole('alert')).toHaveTextContent('Registration failed');
        expect(checkbox).not.toBeChecked();
        expect(checkbox).toBeEnabled();
    });

    it('reports a load failure and disables the checkbox', async () => {
        invokeMock.mockRejectedValueOnce('Settings unavailable');
        const checkbox = renderSetting();

        expect(await screen.findByRole('alert')).toHaveTextContent('Settings unavailable');
        expect(checkbox).toBeDisabled();
    });
});
