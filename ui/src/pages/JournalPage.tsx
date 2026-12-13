import { useMemo, useState } from 'react';
import { Download } from 'lucide-react';
import PageContainer from '@/components/PageContainer';
import { ChoiceSelect } from '@/components/ChoiceSelect';
import { ListSkeleton } from '@/components/Skeleton';
import { EmptyState, ErrorState } from '@/components/StateViews';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { api } from '@/lib/api';
import { describeEvent, endOfLocalDayMs, OUTCOME_LABEL, startOfLocalDayUtc, type EventView, type Outcome } from '@/lib/format';
import { useAsync } from '@/lib/hooks';
import type { AuditEvent } from '@/lib/types';

const PAGE = 50;
const FIRST_LIMIT = 200;
const MAX_LIMIT = 1000;
const ALL = '__all__';

export interface Row {
  e: AuditEvent;
  v: EventView;
}

export interface Filters {
  agent: string;
  toDay: string;
  outcome: string;
  query: string;
}

/** Фильтры журнала. Нижняя граница даты уходит на сервер (`since`), остальное применяется к загруженному. */
export function filterRows(rows: Row[], f: Filters): Row[] {
  const until = f.toDay ? endOfLocalDayMs(f.toDay) : undefined;
  const words = f.query.toLowerCase().split(/\s+/).filter(Boolean);
  return rows.filter(
    (r) =>
      (f.agent === ALL || r.v.agent === f.agent) &&
      (f.outcome === ALL || r.v.outcome === f.outcome) &&
      (until === undefined || Date.parse(r.e.t) <= until) &&
      words.every((w) => r.v.haystack.includes(w)),
  );
}

const ymd = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;

export type Preset = 'today' | 'yesterday' | 'week' | 'month';

export const PRESETS: { id: Preset; label: string }[] = [
  { id: 'today', label: 'Сегодня' },
  { id: 'yesterday', label: 'Вчера' },
  { id: 'week', label: '7 дней' },
  { id: 'month', label: '30 дней' },
];

/** Границы пресета в местных сутках: «Вчера» — вчера целиком, «7 дней» — со дня недельной давности по сегодня. */
export function presetRange(p: Preset, now = new Date()): [string, string] {
  const day = (back: number) => {
    const d = new Date(now.getFullYear(), now.getMonth(), now.getDate() - back);
    return ymd(d);
  };
  if (p === 'today') return [day(0), day(0)];
  if (p === 'yesterday') return [day(1), day(1)];
  if (p === 'week') return [day(6), day(0)];
  return [day(29), day(0)];
}

/** Метка порядка байтов: Excel читает кириллицу в UTF-8 правильно. */
const BOM = String.fromCharCode(0xfeff);

const csvCell = (v: string | number | null) => `"${String(v ?? '').replace(/"/g, '""')}"`;

/** Журнал в CSV: то, что видно в таблице, без значений секретов (их в журнале нет). */
export function toCsv(rows: Row[]): string {
  const head = ['Время', 'Агент', 'Запись', 'Адрес', 'Действие', 'Результат', 'HTTP', 'Подробности'];
  const lines = rows.map(({ e, v }) => [e.t, v.agent, v.record, v.address, v.action, v.result, v.httpStatus, v.detail].map(csvCell).join(','));
  return `${BOM}${[head.map(csvCell).join(','), ...lines].join('\r\n')}\r\n`;
}

export default function JournalPage() {
  const [limit, setLimit] = useState(FIRST_LIMIT);
  const [shown, setShown] = useState(PAGE);
  const [fromDay, setFromDay] = useState('');
  const [toDay, setToDay] = useState('');
  const [agent, setAgent] = useState(ALL);
  const [outcome, setOutcome] = useState(ALL);
  const [query, setQuery] = useState('');

  const since = fromDay ? startOfLocalDayUtc(fromDay) : undefined;
  const { data, error, loading, reload } = useAsync(() => api.audit({ since, limit }), [since, limit], 5000);

  const rows = useMemo<Row[]>(() => (data ?? []).map((e) => ({ e, v: describeEvent(e) })), [data]);
  const agents = useMemo(() => Array.from(new Set(rows.map((r) => r.v.agent))).sort(), [rows]);
  const filtered = useMemo(() => filterRows(rows, { agent, toDay, outcome, query }), [rows, agent, toDay, outcome, query]);
  const visible = filtered.slice(0, shown);
  const canFetchMore = (data?.length ?? 0) >= limit && limit < MAX_LIMIT;
  const hasMore = filtered.length > shown || canFetchMore;
  const filtersOn = Boolean(fromDay || toDay || agent !== ALL || outcome !== ALL || query);
  const activePreset = PRESETS.find((p) => {
    const [a, b] = presetRange(p.id);
    return a === fromDay && b === toDay;
  })?.id;

  function more() {
    if (filtered.length > shown) setShown((n) => n + PAGE);
    else if (canFetchMore) {
      setLimit((l) => Math.min(MAX_LIMIT, l * 2));
      setShown((n) => n + PAGE);
    }
  }

  function reset() {
    setFromDay('');
    setToDay('');
    setAgent(ALL);
    setOutcome(ALL);
    setQuery('');
    setShown(PAGE);
  }

  function applyPreset(p: Preset) {
    const [a, b] = presetRange(p);
    if (activePreset === p) {
      setFromDay('');
      setToDay('');
    } else {
      setFromDay(a);
      setToDay(b);
    }
    setShown(PAGE);
  }

  function downloadCsv() {
    const url = URL.createObjectURL(new Blob([toCsv(filtered)], { type: 'text/csv;charset=utf-8' }));
    const a = document.createElement('a');
    a.href = url;
    a.download = `журнал-брокера-${ymd(new Date())}.csv`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  const outcomeOptions = [{ value: ALL, label: 'Все результаты' }, ...(Object.keys(OUTCOME_LABEL) as Outcome[]).map((o) => ({ value: o, label: OUTCOME_LABEL[o] }))];

  return (
    <PageContainer
      title="Журнал"
      actions={
        <Button variant="outline" onClick={downloadCsv} disabled={filtered.length === 0}>
          <Download className="size-4" aria-hidden />
          Скачать CSV
        </Button>
      }
    >
      <div className="flex flex-col gap-4">
        <p className="text-sm text-muted-foreground">Что и когда делали агенты с записями из хранилища. Значения паролей и тела запросов в журнал не попадают.</p>
        <Card>
          <CardContent className="flex flex-col gap-3">
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="journal-search">Поиск</Label>
              <Input
                id="journal-search"
                type="search"
                autoComplete="off"
                placeholder="Запись, адрес, агент, результат"
                value={query}
                onChange={(e) => {
                  setQuery(e.target.value);
                  setShown(PAGE);
                }}
              />
            </div>
            <div className="flex flex-wrap items-center gap-2" role="group" aria-label="Период">
              {PRESETS.map((p) => (
                <Button key={p.id} type="button" size="sm" variant={activePreset === p.id ? 'default' : 'outline'} aria-pressed={activePreset === p.id} onClick={() => applyPreset(p.id)}>
                  {p.label}
                </Button>
              ))}
            </div>
            <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-[repeat(4,minmax(0,12rem))_auto] lg:items-end">
              <div className="flex flex-col gap-1.5">
                <Label htmlFor="from-day">С даты</Label>
                <Input
                  id="from-day"
                  type="date"
                  value={fromDay}
                  max={toDay || undefined}
                  onChange={(e) => {
                    setFromDay(e.target.value);
                    setShown(PAGE);
                  }}
                />
              </div>
              <div className="flex flex-col gap-1.5">
                <Label htmlFor="to-day">По дату</Label>
                <Input
                  id="to-day"
                  type="date"
                  value={toDay}
                  min={fromDay || undefined}
                  onChange={(e) => {
                    setToDay(e.target.value);
                    setShown(PAGE);
                  }}
                />
              </div>
              <div className="flex flex-col gap-1.5">
                <Label htmlFor="agent-filter">Агент</Label>
                <ChoiceSelect
                  id="agent-filter"
                  value={agent}
                  onChange={(v) => {
                    setAgent(v);
                    setShown(PAGE);
                  }}
                  options={[{ value: ALL, label: 'Все агенты' }, ...agents.map((a) => ({ value: a, label: a }))]}
                />
              </div>
              <div className="flex flex-col gap-1.5">
                <Label htmlFor="outcome-filter">Результат</Label>
                <ChoiceSelect
                  id="outcome-filter"
                  value={outcome}
                  onChange={(v) => {
                    setOutcome(v);
                    setShown(PAGE);
                  }}
                  options={outcomeOptions}
                />
              </div>
              {filtersOn && (
                <Button variant="ghost" onClick={reset}>
                  Сбросить фильтры
                </Button>
              )}
            </div>
          </CardContent>
        </Card>

        {loading && !data ? (
          <ListSkeleton rows={8} />
        ) : error && !data ? (
          <Card>
            <CardContent>
              <ErrorState message={error.message} onRetry={reload} />
            </CardContent>
          </Card>
        ) : filtered.length === 0 ? (
          <Card>
            <CardContent>
              <EmptyState title={filtersOn ? 'По этим фильтрам ничего не нашлось' : 'В журнале пока ничего нет'}>
                {filtersOn ? (
                  <Button variant="outline" size="sm" onClick={reset}>
                    Сбросить фильтры
                  </Button>
                ) : (
                  'Записи появятся, когда агенты начнут пользоваться хранилищем.'
                )}
              </EmptyState>
            </CardContent>
          </Card>
        ) : (
          <>
            <Card className="hidden md:block">
              <CardContent>
                <Table aria-label="Журнал действий" className="table-fixed">
                  <TableHeader>
                    <TableRow>
                      <TableHead className="w-36">Время</TableHead>
                      <TableHead className="w-28">Агент</TableHead>
                      <TableHead>Запись</TableHead>
                      <TableHead>Адрес</TableHead>
                      <TableHead className="w-36">Действие</TableHead>
                      <TableHead className="w-48">Результат</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody data-testid="journal-rows">
                    {visible.map(({ e, v }, i) => (
                      <TableRow key={`${e.t}-${i}`}>
                        <TableCell className="whitespace-nowrap align-top text-muted-foreground" title={v.fullTime}>
                          <time dateTime={e.t}>{v.time}</time>
                        </TableCell>
                        <TableCell className="truncate align-top" title={v.agent}>
                          {v.agent}
                        </TableCell>
                        <TableCell className="break-words align-top">{v.record}</TableCell>
                        <TableCell className="break-all align-top" title={v.address}>
                          {v.address}
                        </TableCell>
                        <TableCell className="align-top">{v.action}</TableCell>
                        <TableCell className="align-top">
                          <Badge variant={v.tone} className="h-auto whitespace-normal py-0.5 text-left">
                            {v.result}
                          </Badge>
                          {v.httpStatus !== null && <div className="mt-1 text-sm text-muted-foreground">Ответ сайта: {v.httpStatus}</div>}
                          {v.detail && <div className="mt-1 text-sm text-muted-foreground">{v.detail}</div>}
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </CardContent>
            </Card>

            <ul className="flex flex-col gap-2 md:hidden" data-testid="journal-cards">
              {visible.map(({ e, v }, i) => (
                <li key={`${e.t}-${i}`}>
                  <Card size="sm">
                    <CardContent className="flex flex-col gap-1">
                      <div className="flex items-start justify-between gap-2">
                        <time dateTime={e.t} className="text-sm text-muted-foreground">
                          {v.time}
                        </time>
                        <Badge variant={v.tone} className="h-auto whitespace-normal py-0.5 text-right">
                          {v.result}
                        </Badge>
                      </div>
                      <p className="text-sm font-medium">
                        {v.agent}: {v.action}
                      </p>
                      {v.record !== '—' && <p className="break-words text-sm">{v.record}</p>}
                      {v.address !== '—' && <p className="break-all text-sm text-muted-foreground">{v.address}</p>}
                      {v.httpStatus !== null && <p className="text-sm text-muted-foreground">Ответ сайта: {v.httpStatus}</p>}
                      {v.detail && <p className="text-sm text-muted-foreground">{v.detail}</p>}
                    </CardContent>
                  </Card>
                </li>
              ))}
            </ul>

            <div className="flex flex-col items-center gap-2">
              <p className="text-sm text-muted-foreground" aria-live="polite">
                Показано {visible.length} из {filtered.length}
                {canFetchMore ? ' загруженных' : ''}
              </p>
              {hasMore ? (
                <Button variant="outline" onClick={more}>
                  Показать ещё
                </Button>
              ) : (
                <p className="text-sm text-muted-foreground">Дальше записей нет</p>
              )}
            </div>
          </>
        )}
      </div>
    </PageContainer>
  );
}
