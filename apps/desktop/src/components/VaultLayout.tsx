import type { ReactNode } from "react";
import { Wordmark } from "./Wordmark";

export function VaultLayout({
  title,
  description,
  children,
}: {
  title: string;
  description?: string;
  children: ReactNode;
}) {
  return (
    <div className="auth-shell">
      <header className="border-b border-line px-8 py-5">
        <Wordmark />
      </header>
      <main className="auth-form">
        <h1 className="page-title">{title}</h1>
        {description && (
          <p className="mt-2 break-words text-sm leading-6 text-muted">
            {description}
          </p>
        )}
        <div className="mt-6">{children}</div>
      </main>
    </div>
  );
}
