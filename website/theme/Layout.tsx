/** @jsxImportSource @ox-content/vite-plugin */
import { raw, usePageProps, type ThemeComponent, type ThemeProps } from "@ox-content/vite-plugin";

const SCREENSHOTS = {
  picker: { src: "picker.png", width: 720, height: 1271 },
  settings: { src: "settings.png", width: 720, height: 1621 },
} as const;

/** Source pixels trimmed from each side of a crop so the panel's own border stays out of frame. */
const CROP_INSET = 16;

const KEY_NAMES: Record<string, string> = {
  "⌘": "Command",
  "↑": "Up arrow",
  "↓": "Down arrow",
  "←": "Left arrow",
  "→": "Right arrow",
  "−": "Minus",
  "=": "Equals",
  ",": "Comma",
};

interface Crop {
  image: keyof typeof SCREENSHOTS;
  y: number;
  height: number;
  alt: string;
}

interface Feature {
  id: string;
  title: string;
  badge?: string;
  details: string;
  crops?: Crop[];
  image?: { src: string; width: number; height: number; alt: string };
}

interface Shortcut {
  keys: string[][];
  action: string;
}

interface Frontmatter extends Record<string, unknown> {
  repository: string;
  hero: { eyebrow: string; heading: string; lede: string; requirements: string[] };
  features: Feature[];
  shortcuts: Shortcut[];
}

function Waveform({ class: className }: { class?: string }) {
  return (
    <svg class={className} viewBox="0 0 24 24" width="24" height="24" aria-hidden="true">
      <g fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round">
        <path d="M4 10v4M8 7v10M12 3.5v17M16 7v10M20 10v4" />
      </g>
    </svg>
  );
}

function CropView({ image, y, height, alt }: Crop) {
  const shot = SCREENSHOTS[image];
  const visible = shot.width - CROP_INSET * 2;
  const frame = `aspect-ratio:${visible}/${height}`;
  const img = [
    `width:${((shot.width / visible) * 100).toFixed(3)}%`,
    `margin-left:${((-CROP_INSET / visible) * 100).toFixed(3)}%`,
    `translate:0 ${((-y / shot.height) * 100).toFixed(3)}%`,
  ].join(";");
  return (
    <div class="crop" style={frame}>
      <img
        src={shot.src}
        width={shot.width}
        height={shot.height}
        alt={alt}
        style={img}
        loading="lazy"
        decoding="async"
      />
    </div>
  );
}

function FeatureCard({ id, title, badge, details, crops, image }: Feature) {
  return (
    <li class={`feature feature--${id}`}>
      <div class="feature__well">
        {crops?.map((crop) => <CropView {...crop} />)}
        {image && (
          <img
            class="feature__shot"
            src={image.src}
            width={image.width}
            height={image.height}
            alt={image.alt}
            loading="lazy"
            decoding="async"
          />
        )}
      </div>
      <h3>
        {title}
        {badge && <span class="badge">{badge}</span>}
      </h3>
      <p>{details}</p>
    </li>
  );
}

function Key({ label }: { label: string }) {
  const name = KEY_NAMES[label];
  if (!name) return <kbd>{label}</kbd>;
  return (
    <kbd>
      <span aria-hidden="true">{label}</span>
      <span class="visually-hidden">{name}</span>
    </kbd>
  );
}

function ShortcutRow({ keys, action }: Shortcut) {
  return (
    <tr>
      <th scope="row">
        {keys.map((combo, index) => (
          <span class="alternative">
            {index > 0 && <span class="or">or </span>}
            <span class="combo">
              {combo.map((label) => (
                <Key label={label} />
              ))}
            </span>{" "}
          </span>
        ))}
      </th>
      <td>{action}</td>
    </tr>
  );
}

function Page({ css, children }: ThemeProps & { css: string }) {
  const page = usePageProps<Frontmatter>();
  const { hero, features, shortcuts, repository } = page.frontmatter;
  const { picker, settings } = SCREENSHOTS;

  return (
    <html lang="en-GB">
      <head>
        <meta charset="utf-8" />
        <meta name="viewport" content="width=device-width, initial-scale=1" />
        <title>{`${page.title} — audio device switching for the macOS menu bar`}</title>
        <meta name="description" content={page.description} />
        <meta name="color-scheme" content="light dark" />
        <meta property="og:title" content={page.title} />
        <meta property="og:description" content={page.description} />
        <meta property="og:type" content="website" />
        <link
          rel="icon"
          href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'%3E%3Crect width='24' height='24' rx='6' fill='%232b2e37'/%3E%3Cpath d='M6 10.5v3M9 8v8M12 5.5v13M15 8v8M18 10.5v3' stroke='%232f8bff' stroke-width='1.8' stroke-linecap='round'/%3E%3C/svg%3E"
        />
        <style>{raw(css)}</style>
      </head>
      <body>
        <a class="skip-link" href="#main">
          Skip to content
        </a>

        <header class="site-header wrap">
          <a class="wordmark" href="#top" aria-label={`${page.title} home`}>
            <Waveform class="wordmark__glyph" />
            <span>{page.title}</span>
          </a>
          <nav aria-label="Sections">
            <ul>
              <li>
                <a href="#features">Features</a>
              </li>
              <li>
                <a href="#keyboard">Keyboard</a>
              </li>
              <li>
                <a href="#install">Install</a>
              </li>
            </ul>
          </nav>
        </header>

        <main id="main">
          <section class="hero wrap" id="top" aria-labelledby="hero-heading">
            <div class="hero__copy">
              <p class="eyebrow">{hero.eyebrow}</p>
              <h1 id="hero-heading">{hero.heading}</h1>
              <p class="lede">{hero.lede}</p>
              <p class="actions">
                <a class="button button--primary" href="#install">
                  Install with Homebrew
                </a>
                <a class="button" href={repository}>
                  View on GitHub
                </a>
              </p>
              <ul class="requirements" aria-label="Requirements">
                {hero.requirements.map((item) => (
                  <li>{item}</li>
                ))}
              </ul>
            </div>

            <figure class="stage">
              <div class="stage__menubar" aria-hidden="true">
                <span class="stage__clock">Sat 5 Dec&ensp;09:41</span>
                <span class="stage__icon">
                  <Waveform />
                </span>
              </div>
              <img
                class="stage__panel"
                src={picker.src}
                width={picker.width}
                height={picker.height}
                alt="The Device Switcher picker open beneath its menu bar icon: two microphones under Input, three outputs under Output, each list numbered by priority, with a volume slider for each."
              />
            </figure>
          </section>

          <section class="features wrap" id="features" aria-labelledby="features-heading">
            <h2 id="features-heading">What it does</h2>
            <p class="section-lede">
              Everything lives in one panel under the menu bar icon.
            </p>
            <ul class="feature-grid">
              {features.map((feature) => (
                <FeatureCard {...feature} />
              ))}
            </ul>
          </section>

          <section class="keyboard wrap" id="keyboard" aria-labelledby="keyboard-heading">
            <div class="keyboard__copy">
              <h2 id="keyboard-heading">Keyboard first</h2>
              <p class="section-lede">
                Open the picker, then do everything without reaching for the pointer. Clicking and dragging rows works
                too.
              </p>
              <div class="table-scroll">
                <table class="shortcuts">
                  <thead>
                    <tr>
                      <th scope="col">Keys</th>
                      <th scope="col">Action</th>
                    </tr>
                  </thead>
                  <tbody>
                    {shortcuts.map((shortcut) => (
                      <ShortcutRow {...shortcut} />
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
            <figure class="keyboard__shot">
              <img
                src={settings.src}
                width={settings.width}
                height={settings.height}
                alt="The full picker with Settings expanded, showing toggles for Auto-switch by priority, Compact rows, Microphone activity and Audio output activity above the shortcut hints."
                loading="lazy"
                decoding="async"
              />
              <figcaption>Settings expanded, with the shortcut hints along the bottom.</figcaption>
            </figure>
          </section>

          <section class="prose wrap">{children}</section>
        </main>

        <footer class="site-footer wrap">
          <p>
            <Waveform class="wordmark__glyph" />
            {page.title} is built in Rust with <a href="https://github.com/anomalyco/rune">Rune</a> and CoreAudio.
          </p>
          <p>
            MIT licence · <a href={repository}>Source (private)</a>
          </p>
        </footer>
      </body>
    </html>
  );
}

export function createLayout(css: string): ThemeComponent {
  return ({ children }) => <Page css={css}>{children}</Page>;
}
