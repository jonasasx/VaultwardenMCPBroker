import { cn } from '@/lib/utils';

/** Заглушка загружающегося блока. Скринридерам сообщает о загрузке через role=status родителя. */
export function Skeleton({ className }: { className?: string }) {
  return <div aria-hidden className={cn('animate-pulse rounded-md bg-muted', className)} />;
}

export function PageSkeleton({ label = 'Загрузка…' }: { label?: string }) {
  return (
    <div role="status" aria-label={label} className="flex flex-col gap-4" data-testid="skeleton">
      <Skeleton className="h-40 w-full rounded-xl" />
      <Skeleton className="h-6 w-1/3" />
      <Skeleton className="h-24 w-full rounded-xl" />
    </div>
  );
}

export function ListSkeleton({ rows = 5 }: { rows?: number }) {
  return (
    <div role="status" aria-label="Загрузка…" className="flex flex-col gap-2" data-testid="skeleton">
      {Array.from({ length: rows }, (_, i) => (
        <Skeleton key={i} className="h-10 w-full" />
      ))}
    </div>
  );
}
