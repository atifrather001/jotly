/** @type {import('tailwindcss').Config} */
export default {
  content: ['./index.html', './src/**/*.{ts,tsx}'],
  darkMode: ['class', ':root:not(.theme-light)'],
  theme: {
    extend: {
      colors: {
        bg: 'var(--bg)',
        fg: 'var(--fg)',
        surface: 'var(--surface)',
        'surface-2': 'var(--surface-2)',
        muted: 'var(--muted)',
        'fg-muted': 'var(--fg-muted)',
        border: 'var(--border)',
        input: 'var(--input)',
        accent: 'var(--accent-text)',
        'accent-strong': 'var(--accent-strong)',
        'accent-fg': 'var(--accent-fg)',
        destructive: 'var(--destructive)',
      },
      borderRadius: {
        lg: 'var(--radius)',
        md: 'var(--radius-input)',
        sm: 'var(--radius-small)',
      },
      fontFamily: {
        sans: ['Inter', 'system-ui', '-apple-system', 'Segoe UI', 'sans-serif'],
        mono: ['ui-monospace', 'SF Mono', 'Cascadia Mono', 'Consolas', 'monospace'],
      },
    },
  },
  corePlugins: { preflight: false },
  plugins: [],
};
