import { Fragment, useState } from 'react'
import { Bell, ChevronRight, Keyboard, LogOut, Moon, PanelLeftClose, PanelLeftOpen, Settings, UserRound } from 'lucide-react'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { Segmented } from '@/components/ui/segmented'
import { Kbd, Avatar } from '@/components/ui/misc'
import { Badge } from '@/components/ui/badge'
import { AXES, attentionOf, currentTab, isExpanded, sectionOf, type NavAxis } from './nav'
import { useNavCounts } from './useNavCounts'
import { initialsOf, nameOf } from '@/data/profile'
import { useUnreadCount } from '@/data/notifications'
import { useAccount, useOrganisations, useSignOut } from '@/auth/session'
import { useTheme, type ThemePref } from '@/lib/theme'
import { setRailOpen, useRailOpen } from '@/lib/rail'
import { Link, isActivePath, useLocation, useNavigate } from '@/lib/router'
import { Logo } from '@/components/ft/Logo'

const Count = ({ n }: { n: number }) => <span className="rail-count" aria-label={`${n} need attention`}>{n}</span>

function Flyout({ axis, pathname, counts }: { axis: NavAxis; pathname: string; counts: Record<string, number> }) {
  const current = currentTab(axis.tabs, pathname)
  return (
    <div className="rail-fly">
      <div className="rail-fly-panel">
        <span className="rail-fly-title">{axis.label}</span>
        {axis.tabs.length > 1
          ? axis.tabs.map((tab) => (
              <Link key={tab.to} to={tab.to} aria-current={current?.to === tab.to ? 'page' : undefined} className="rail-fly-item">
                <tab.icon className="size-3.5" aria-hidden />
                <span className="flex-1">{tab.label}</span>
                {tab.badge && counts[tab.to] ? <Count n={counts[tab.to]} /> : null}
              </Link>
            ))
          : null}
      </div>
    </div>
  )
}

export function Sidebar({ onOpenShortcuts }: { onOpenShortcuts: () => void }) {
  const { pathname } = useLocation()
  const counts = useNavCounts()
  const account = useAccount()
  const { active } = useOrganisations()
  const signingOut = useSignOut()
  const { pref, setPref } = useTheme()
  const navigate = useNavigate()
  const unread = useUnreadCount()
  const open = useRailOpen()
  const [toggled, setToggled] = useState<Record<string, boolean>>({})
  const who = account ? nameOf(account) : null
  const initials = who ? initialsOf(who) : '??'
  const onSettings = isActivePath(pathname, '/settings')
  const section = sectionOf(pathname)
  const tab = section ? currentTab(section.tabs, pathname) : undefined
  const flip = (key: string) => setToggled((was) => ({ ...was, [key]: !isExpanded(was, key, section?.key) }))
  return (
    <aside className="rail hidden md:flex" data-open={open} aria-label="Primary">
      <div className="rail-brand">
        <Link to="/" className="rail-home" aria-label="FerrisTrace home">
          <Logo className="size-7 shrink-0" />
          <span className="rail-label rail-brand-name">FerrisTrace</span>
        </Link>
        <button type="button" className="rail-collapse" aria-label="Collapse the sidebar" title="Collapse the sidebar  [" onClick={() => setRailOpen(false)}>
          <PanelLeftClose className="size-4" aria-hidden />
        </button>
      </div>
      <nav aria-label="Main" className="rail-nav">
        {AXES.map((axis) => {
          const here = section?.key === axis.key
          const alert = attentionOf(axis, counts)
          const grouped = open && axis.tabs.length > 1
          const shown = grouped && isExpanded(toggled, axis.key, section?.key)
          return (
            <Fragment key={axis.key}>
              {open && axis.heading ? <span className="rail-heading">{axis.heading}</span> : null}
              <div className="rail-group">
                {grouped ? (
                  <button type="button" aria-expanded={shown} data-current={here && !shown} onClick={() => flip(axis.key)} className="rail-item">
                    <axis.icon className="rail-icon" aria-hidden />
                    <span className="rail-label">{axis.label}</span>
                    {alert && !shown ? <Count n={alert} /> : null}
                    <ChevronRight className="rail-chevron" aria-hidden />
                  </button>
                ) : (
                  <Link to={axis.tabs[0].to} aria-current={here ? 'page' : undefined} aria-label={open ? undefined : axis.label} className="rail-item">
                    <axis.icon className="rail-icon" aria-hidden />
                    <span className="rail-label">{axis.label}</span>
                    {alert ? <Count n={alert} /> : null}
                  </Link>
                )}
                {shown ? (
                  <ul className="rail-children">
                    {axis.tabs.map((child) => (
                      <li key={child.to}>
                        <Link to={child.to} aria-current={here && tab?.to === child.to ? 'page' : undefined} className="rail-item rail-child">
                          <span className="rail-label">{child.label}</span>
                          {child.badge && counts[child.to] ? <Count n={counts[child.to]} /> : null}
                        </Link>
                      </li>
                    ))}
                  </ul>
                ) : null}
                {open ? null : <Flyout axis={axis} pathname={pathname} counts={counts} />}
              </div>
            </Fragment>
          )
        })}
      </nav>
      <div className="rail-foot">
        {open ? null : (
          <div className="rail-group">
            <button type="button" className="rail-item" aria-label="Expand the sidebar" onClick={() => setRailOpen(true)}>
              <PanelLeftOpen className="rail-icon" aria-hidden />
            </button>
            <div className="rail-fly"><div className="rail-fly-panel"><span className="rail-fly-title">Expand the sidebar <Kbd>[</Kbd></span></div></div>
          </div>
        )}
        <div className="rail-group">
          <Link to="/settings" aria-label={open ? undefined : 'Settings'} aria-current={onSettings ? 'page' : undefined} className="rail-item">
            <Settings className="rail-icon" aria-hidden />
            <span className="rail-label">Settings</span>
          </Link>
          {open ? null : <div className="rail-fly"><div className="rail-fly-panel"><span className="rail-fly-title">Settings</span></div></div>}
        </div>
        <Popover>
          <PopoverTrigger asChild>
            <button type="button" aria-label="Account menu" className="rail-item rail-account">
              <Avatar initials={initials} src={account?.photo} />
              <span className="rail-label rail-who">
                <span className="truncate">{who ?? 'Signed in'}</span>
                <span className="truncate text-caption font-normal text-faint-foreground">{active ? `${active.name} · ${active.role}` : account?.email ?? ''}</span>
              </span>
            </button>
          </PopoverTrigger>
          <PopoverContent side="right" align="end" className="w-[264px] p-1">
            <div className="mb-1 flex items-center gap-2.5 border-b px-2 pb-2.5 pt-2">
              <Avatar initials={initials} src={account?.photo} />
              <div className="flex min-w-0 flex-1 flex-col leading-[17px]">
                <span className="truncate text-control font-semibold">{who ?? 'Signed in'}</span>
                <span className="truncate text-caption text-muted-foreground">{account?.email ?? '—'}</span>
              </div>
              {active ? <Badge variant="accent">{active.role}</Badge> : null}
            </div>
            <MenuItem icon={<Bell />} onClick={() => navigate('/notifications')} hint={unread > 0 ? <Badge variant="accent">{unread}</Badge> : undefined}>Notifications</MenuItem>
            <MenuItem icon={<UserRound />} onClick={() => navigate('/settings/profile')}>Profile</MenuItem>
            <div className="flex h-[30px] items-center gap-2 px-2 text-control">
              <Moon className="size-3.5" aria-hidden />Theme
              <span className="ml-auto"><Segmented size="sm" label="Theme" value={pref} onChange={(v: ThemePref) => setPref(v)} options={[{ value: 'system', label: 'System' }, { value: 'light', label: 'Light' }, { value: 'dark', label: 'Dark' }]} /></span>
            </div>
            <MenuItem icon={<Keyboard />} onClick={onOpenShortcuts} hint={<Kbd>?</Kbd>}>Keyboard shortcuts</MenuItem>
            <div className="my-1 h-px bg-border" />
            <MenuItem icon={<LogOut />} onClick={() => signingOut.mutate()}>Sign out</MenuItem>
          </PopoverContent>
        </Popover>
      </div>
    </aside>
  )
}

function MenuItem({ icon, children, hint, onClick }: { icon: React.ReactNode; children: React.ReactNode; hint?: React.ReactNode; onClick?: () => void }) {
  return (
    <button type="button" onClick={onClick} className="flex h-[30px] w-full cursor-pointer items-center gap-2 rounded-sm px-2 text-left text-control text-foreground hover:bg-muted focus-visible:bg-muted focus-visible:outline-none [&>svg]:size-3.5">
      {icon}
      <span className="flex-1">{children}</span>
      {hint}
    </button>
  )
}
