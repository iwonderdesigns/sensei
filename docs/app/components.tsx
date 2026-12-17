import type { ReactNode } from "react";

export const REPO = "https://github.com/iwonderdesigns/sensei";

export type Line = string | { c: string } | { out: string };

export function Term({ lines }: { lines: Line[] }) {
  return (
    <pre className="term">
      {lines.map((line, i) => {
        if (line === "") {
          return <div key={i}>{"\u00a0"}</div>;
        }
        if (typeof line === "string") {
          return (
            <div key={i} className="ps">
              {line}
            </div>
          );
        }
        if ("c" in line) {
          return (
            <div key={i} className="c">
              # {line.c}
            </div>
          );
        }
        return (
          <div key={i} className="out">
            {line.out}
          </div>
        );
      })}
    </pre>
  );
}

export function Shot({ src, alt, caption }: { src: string; alt: string; caption: string }) {
  return (
    <figure className="shot">
      <img src={src} alt={alt} width={900} loading="lazy" />
      <figcaption>{caption}</figcaption>
    </figure>
  );
}

export function Keys({ rows }: { rows: [string, string][] }) {
  return (
    <table>
      <thead>
        <tr>
          <th>key</th>
          <th>action</th>
        </tr>
      </thead>
      <tbody>
        {rows.map(([key, desc]) => (
          <tr key={key}>
            <td>
              <code>{key}</code>
            </td>
            <td>{desc}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

const NAV = [
  ["home", "/"],
  ["desktop", "/desktop"],
  ["recording", "/recording"],
  ["secrets", "/secrets"],
  ["notes", "/notes"],
  ["memory", "/memory"],
] as const;

export function Shell({
  current,
  title,
  children,
}: {
  current: (typeof NAV)[number][0];
  title: string;
  children: ReactNode;
}) {
  return (
    <>
      <header>
        <div className="bar">
          <a className="brand" href="/">
            <img src="/sensei.svg" width="42" height="42" alt="" />
            Sensei
          </a>
          <nav aria-label="Documentation">
            {NAV.map(([label, href]) => (
              <a key={label} href={href} aria-current={current === label ? "page" : undefined}>
                {label}
              </a>
            ))}
          </nav>
          <a className="repo" href={REPO}>GitHub ↗</a>
        </div>
      </header>
      <main>
        {current !== "home" && <h1>{title}</h1>}
        {children}
      </main>
    </>
  );
}

export function Prompt({ command }: { command: string }) {
  return (
    <div className="prompt-line">
      <span className="user">you@machine</span>:~$ {command}
      <span className="cursor" />
    </div>
  );
}
