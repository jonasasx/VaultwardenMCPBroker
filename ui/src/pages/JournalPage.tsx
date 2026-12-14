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
import { t as translate, useT } from '@/i18n/runtime';
import { api } from '@/lib/api';
import { describeEvent, endOfLocalDayMs, OUTCOMES, outcomeLabel, startOfLocalDayUtc, type EventView } from '@/lib/format';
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

/** Journal filters. The lower date bound goes to the server (`since`), the rest applies to what is loaded. */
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

export const PRESETS: { id: Preset }[] = [{ id: 'today' }, { id: 'yesterday' }, { id: 'week' }, { id: 'month' }];

const PRESET_KEY = {
  today: 'journal.period.today',
  yesterday: 'journal.period.yesterday',
  week: 'journal.period.week',
  month: 'journal.period.month',
} as const;

/** Preset bounds in local days: "Yesterday" is the whole of yesterday, "7 days" runs from six days ago to today. */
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

/** Byte order mark: Excel reads UTF-8 (Cyrillic, CJK) correctly. */
const BOM = String.fromCharCode(0xfeff);

const csvCell = (v: string | number | null) => `"${String(v ?? '').replace(/"/g, '""')}"`;

/** The log as CSV: what the table shows, without secret values (the log has none). */
export function toCsv(rows: Row[]): string {
  const head = [
    translate('journal.csv.time'),
    translate('journal.csv.agent'),
    translate('journal.csv.item'),
    translate('journal.csv.address'),
    translate('journal.csv.action'),
    translate('journal.csv.result'),
    translate('journal.csv.http'),
    translate('journal.csv.details'),
  ];
  const lines = rows.map(({ e, v }) => [e.t, v.agent, v.record, v.address, v.action, v.result, v.httpStatus, v.detail].map(csvCell).join(','));
  return `${BOM}${[head.map(csvCell).join(','), ...lines].join('\r\n')}\r\n`;
}

export default function JournalPage() {
  const t = useT();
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
    a.download = t('journal.csv.fileName', { date: ymd(new Date()) });
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  const outcomeOptions = [{ value: ALL, label: t('journal.filter.allResults') }, ...OUTCOMES.map((o) => ({ value: o, label: outcomeLabel(o) }))];

  return (
    <PageContainer
      title={t('journal.title')}
      actions={
        <Button variant="outline" onClick={downloadCsv} disabled={filtered.length === 0}>
          <Download className="size-4" aria-hidden />
          {t('journal.download')}
        </Button>
      }
    >
      <div className="flex flex-col gap-4">
        <p className="text-sm text-muted-foreground">{t('journal.intro')}</p>
        <Card>
          <CardContent className="flex flex-col gap-3">
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="journal-search">{t('journal.search.label')}</Label>
              <Input
                id="journal-search"
                type="search"
                autoComplete="off"
                placeholder={t('journal.search.placeholder')}
                value={query}
                onChange={(e) => {
                  setQuery(e.target.value);
                  setShown(PAGE);
                }}
              />
            </div>
            <div className="flex flex-wrap items-center gap-2" role="group" aria-label={t('journal.period.group')}>
              {PRESETS.map((p) => (
                <Button key={p.id} type="button" size="sm" variant={activePreset === p.id ? 'default' : 'outline'} aria-pressed={activePreset === p.id} onClick={() => applyPreset(p.id)}>
                  {t(PRESET_KEY[p.id])}
                </Button>
              ))}
            </div>
            <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-[repeat(4,minmax(0,12rem))_auto] lg:items-end">
              <div className="flex flex-col gap-1.5">
                <Label htmlFor="from-day">{t('journal.filter.fromDate')}</Label>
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
                <Label htmlFor="to-day">{t('journal.filter.toDate')}</Label>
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
                <Label htmlFor="agent-filter">{t('journal.filter.agent')}</Label>
                <ChoiceSelect
                  id="agent-filter"
                  value={agent}
                  onChange={(v) => {
                    setAgent(v);
                    setShown(PAGE);
                  }}
                  options={[{ value: ALL, label: t('journal.filter.allAgents') }, ...agents.map((a) => ({ value: a, label: a }))]}
                />
              </div>
              <div className="flex flex-col gap-1.5">
                <Label htmlFor="outcome-filter">{t('journal.filter.result')}</Label>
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
                  {t('journal.filter.reset')}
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
              <EmptyState title={filtersOn ? t('journal.empty.filtered') : t('journal.empty.none')}>
                {filtersOn ? (
                  <Button variant="outline" size="sm" onClick={reset}>
                    {t('journal.filter.reset')}
                  </Button>
                ) : (
                  t('journal.empty.hint')
                )}
              </EmptyState>
            </CardContent>
          </Card>
        ) : (
          <>
            <Card className="hidden md:block">
              <CardContent>
                <Table aria-label={t('journal.table.aria')} className="table-fixed">
                  <TableHeader>
                    <TableRow>
                      <TableHead className="w-36">{t('journal.table.time')}</TableHead>
                      <TableHead className="w-28">{t('journal.table.agent')}</TableHead>
                      <TableHead>{t('journal.table.item')}</TableHead>
                      <TableHead>{t('journal.table.address')}</TableHead>
                      <TableHead className="w-36">{t('journal.table.action')}</TableHead>
                      <TableHead className="w-48">{t('journal.table.result')}</TableHead>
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
                          {v.httpStatus !== null && <div className="mt-1 text-sm text-muted-foreground">{t('journal.siteReply', { status: v.httpStatus })}</div>}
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
                      {v.httpStatus !== null && <p className="text-sm text-muted-foreground">{t('journal.siteReply', { status: v.httpStatus })}</p>}
                      {v.detail && <p className="text-sm text-muted-foreground">{v.detail}</p>}
                    </CardContent>
                  </Card>
                </li>
              ))}
            </ul>

            <div className="flex flex-col items-center gap-2">
              <p className="text-sm text-muted-foreground" aria-live="polite">
                {t(canFetchMore ? 'journal.shownLoaded' : 'journal.shown', { shown: visible.length, total: filtered.length })}
              </p>
              {hasMore ? (
                <Button variant="outline" onClick={more}>
                  {t('journal.showMore')}
                </Button>
              ) : (
                <p className="text-sm text-muted-foreground">{t('journal.noMore')}</p>
              )}
            </div>
          </>
        )}
      </div>
    </PageContainer>
  );
}
