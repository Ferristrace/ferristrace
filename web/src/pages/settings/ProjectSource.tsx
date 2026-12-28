import { ExternalLink, Plus } from 'lucide-react'
import { useState } from 'react'
import { toast } from 'sonner'
import { because } from '@/auth/client'
import { useOrganisations } from '@/auth/session'
import { Button } from '@/components/ui/button'
import { Card, CardHeader, CardTitle } from '@/components/ui/card'
import { Dialog, DialogContent, DialogFooter } from '@/components/ui/dialog'
import { Field, Input, NativeSelect } from '@/components/ui/input'
import { Table, Td, Th, Tr } from '@/components/ui/misc'
import { useCatalogue } from '@/data/projects'
import { useServices } from '@/data/services'
import {
  FORGES,
  forgeOf,
  repositoryName,
  repositoryProblem,
  useLinkSource,
  useSourceLinks,
  useUnlinkSource,
  webUrlOf,
  type Forge,
  type SourceLink,
} from '@/data/source'
import { Link } from '@/lib/router'
import { useScope } from '@/lib/scope'
import { H } from './parts'

type Form = { editing: boolean; perService: boolean; link: SourceLink & { service: string } }

const blank = (perService: boolean): Form => ({
  editing: false,
  perService,
  link: { service: '', forge: 'github', url: '', tag_prefix: 'v', runtime_root: '', source_root: '' },
})

const forgeName = (forge: Forge) => FORGES.find((one) => one.value === forge)?.label ?? forge

const appliesTo = (service: string | null) => service ?? 'Whole project'

export function ProjectSource() {
  const { active } = useOrganisations()
  const { projects, nothing: noCatalogue } = useCatalogue()
  const { project: chosen } = useScope()
  const project = (projects ?? []).find((one) => one.id === chosen) ?? projects?.[0]
  const { links, nothing } = useSourceLinks(project?.id)
  const link = useLinkSource(project?.id)
  const unlink = useUnlinkSource(project?.id)
  const [form, setForm] = useState<Form | null>(null)
  const [removing, setRemoving] = useState<SourceLink | null>(null)
  const mayChange = active?.role === 'owner' || active?.role === 'admin'

  if (!project) {
    return (
      <>
        <H title="Source code" sub="The repositories that hold the code of a project." />
        <Card className="px-4 py-3 text-control text-muted-foreground">
          {projects ? <>This organisation holds no project yet. <Link to="/settings/projects">Make one</Link> and come back.</> : noCatalogue}
        </Card>
      </>
    )
  }

  const hasDefault = (links ?? []).some((one) => one.service === null)

  return (
    <>
      <H title="Source code" sub={`The repository that holds the code of project ${project.name}. A service that lives elsewhere can have its own.`}>
        {mayChange && links ? <Button variant="primary" size="sm" onClick={() => setForm(blank(hasDefault))}><Plus />Link a repository</Button> : null}
      </H>
      {mayChange ? null : <span className="text-control text-muted-foreground">Only an owner or an administrator can link a repository.</span>}
      <Card className="overflow-hidden">
        <CardHeader><CardTitle>Repositories</CardTitle></CardHeader>
        {links ? (
          <div className="overflow-x-auto">
            <Table aria-label="Linked repositories" className="min-w-[620px]">
              <thead>
                <tr>
                  <Th className="w-[160px]">Applies to</Th>
                  <Th>Repository</Th>
                  <Th className="w-[110px]">Tags</Th>
                  <Th>Folders</Th>
                  {mayChange ? <Th className="w-[140px]"><span className="sr-only">Actions</span></Th> : null}
                </tr>
              </thead>
              <tbody>
                {links.length === 0 ? <Tr><Td colSpan={mayChange ? 5 : 4} className="text-muted-foreground">No repository is linked yet.</Td></Tr> : null}
                {links.map((one) => (
                  <Tr key={one.service ?? ''}>
                    <Td className={one.service === null ? 'font-semibold' : 'break-all font-mono'}>{appliesTo(one.service)}</Td>
                    <Td>
                      <a href={one.url} target="_blank" rel="noreferrer noopener" className="inline-flex items-center gap-1 break-all font-mono">
                        {repositoryName(one.url)}
                        <ExternalLink className="size-3 shrink-0" aria-hidden />
                      </a>
                      <span className="block text-caption text-muted-foreground">{forgeName(one.forge)}, {new URL(one.url).host}</span>
                    </Td>
                    <Td className="font-mono">{one.tag_prefix}1.2.3</Td>
                    <Td className="break-all text-caption">{one.runtime_root || one.source_root ? <span className="font-mono">{one.runtime_root || '(any)'} → {one.source_root || '/'}</span> : <span className="text-muted-foreground">Same as the repository</span>}</Td>
                    {mayChange ? (
                      <Td numeric>
                        <span className="inline-flex gap-1">
                          <Button variant="ghost" size="sm" aria-label={`Edit the repository of ${appliesTo(one.service)}`} onClick={() => setForm({ editing: true, perService: one.service !== null, link: { ...one, service: one.service ?? '' } })}>Edit</Button>
                          <Button variant="ghost" size="sm" className="text-destructive-text" aria-label={`Unlink the repository of ${appliesTo(one.service)}`} onClick={() => setRemoving(one)}>Unlink</Button>
                        </span>
                      </Td>
                    ) : null}
                  </Tr>
                ))}
              </tbody>
            </Table>
          </div>
        ) : <div className="px-4 py-3 text-control text-muted-foreground">{nothing}</div>}
      </Card>
      <Dialog open={form !== null} onOpenChange={(open) => !open && setForm(null)}>
        <DialogContent size="sm" title={form?.editing ? `Repository of ${appliesTo(form.perService ? form.link.service : null)}` : 'Link a repository'} description="FerrisTrace keeps the address only. It reads nothing from the repository.">
          {form ? (
            <LinkForm
              form={form}
              busy={link.isPending}
              taken={(links ?? []).map((one) => one.service)}
              onChange={setForm}
              onCancel={() => setForm(null)}
              onSubmit={(asked) =>
                link.mutate(asked, {
                  onSuccess: () => {
                    setForm(null)
                    toast.success('Repository linked')
                  },
                  onError: (error) => toast.error(because(error, 'The repository was not linked')),
                })
              }
            />
          ) : null}
        </DialogContent>
      </Dialog>
      <Dialog open={removing !== null} onOpenChange={(open) => !open && setRemoving(null)}>
        <DialogContent role="alertdialog" title={`Unlink ${removing ? repositoryName(removing.url) : 'this repository'}?`} description={removing?.service ? `The service ${removing.service} goes back to the repository of the whole project, if there is one. Nothing changes in the repository.` : 'Services with their own repository keep it. Nothing changes in the repository.'}>
          <DialogFooter>
            <Button onClick={() => setRemoving(null)}>Cancel</Button>
            <Button
              variant="destructive"
              disabled={unlink.isPending}
              onClick={() => {
                if (!removing) return
                unlink.mutate(removing.service, {
                  onSuccess: () => {
                    setRemoving(null)
                    toast.success('Repository unlinked')
                  },
                  onError: (error) => toast.error(because(error, 'The repository was not unlinked')),
                })
              }}
            >
              Unlink
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  )
}

function LinkForm({ form, busy, taken, onChange, onCancel, onSubmit }: {
  form: Form
  busy: boolean
  taken: (string | null)[]
  onChange: (form: Form) => void
  onCancel: () => void
  onSubmit: (link: SourceLink) => void
}) {
  const services = useServices()
  const { link, perService, editing } = form
  const set = (part: Partial<Form['link']>) => onChange({ ...form, link: { ...link, ...part } })
  const service = perService ? link.service.trim() : null
  const already = !editing && taken.includes(service)
  const problem = repositoryProblem(link.forge, link.url)
  const unnamed = service === ''

  return (
    <form
      className="flex flex-col gap-4"
      onSubmit={(event) => {
        event.preventDefault()
        onSubmit({ ...link, service, url: webUrlOf(link.url) })
      }}
    >
      {editing ? null : (
        <div className="grid grid-cols-2 gap-3 max-md:grid-cols-1">
          <Field label="Applies to" htmlFor="ps-a">
            <NativeSelect id="ps-a" value={perService ? 'service' : 'project'} onChange={(event) => onChange({ ...form, perService: event.target.value === 'service' })}>
              <option value="project">Whole project</option>
              <option value="service">One service</option>
            </NativeSelect>
          </Field>
          {perService ? (
            <Field label="Service" htmlFor="ps-s" hint="As service.name spells it.">
              <Input id="ps-s" mono list="ps-services" value={link.service} onChange={(event) => set({ service: event.target.value })} />
              <datalist id="ps-services">{services.map((one) => <option key={one.name} value={one.name} />)}</datalist>
            </Field>
          ) : null}
        </div>
      )}
      <Field label="Repository" htmlFor="ps-u" hint="The web address or the ssh one.">
        <Input
          id="ps-u"
          mono
          autoFocus
          placeholder="https://github.com/acme/shop"
          value={link.url}
          aria-invalid={link.url !== '' && problem ? true : undefined}
          onChange={(event) => set({ url: event.target.value, forge: forgeOf(event.target.value) ?? link.forge })}
        />
      </Field>
      <div className="grid grid-cols-2 gap-3">
        <Field label="Hosted on" htmlFor="ps-f">
          <NativeSelect id="ps-f" value={link.forge} onChange={(event) => set({ forge: event.target.value as Forge })}>
            {FORGES.map((one) => <option key={one.value} value={one.value}>{one.label}</option>)}
          </NativeSelect>
        </Field>
        <Field label="Tag prefix" htmlFor="ps-t" hint={<>Version 1.2.3 is tag <span className="font-mono">{link.tag_prefix}1.2.3</span></>}>
          <Input id="ps-t" mono value={link.tag_prefix} onChange={(event) => set({ tag_prefix: event.target.value })} />
        </Field>
      </div>
      <div className="grid grid-cols-2 gap-3">
        <Field label="Folder in stack traces" htmlFor="ps-r" hint="Where the code runs, like /app. For Java, the package, like com/acme. Blank if paths are already relative.">
          <Input id="ps-r" mono value={link.runtime_root} onChange={(event) => set({ runtime_root: event.target.value })} />
        </Field>
        <Field label="Folder in the repository" htmlFor="ps-o" hint="Where the same code lives, like services/api. Blank for the root.">
          <Input id="ps-o" mono value={link.source_root} onChange={(event) => set({ source_root: event.target.value })} />
        </Field>
      </div>
      {link.url !== '' && problem ? <span className="text-caption text-destructive-text">{problem}</span> : null}
      {already ? <span className="text-caption text-muted-foreground">{appliesTo(service)} already has a repository. Linking replaces it.</span> : null}
      <DialogFooter>
        <Button type="button" onClick={onCancel}>Cancel</Button>
        <Button variant="primary" type="submit" disabled={busy || problem !== null || unnamed}>{editing ? 'Save' : 'Link'}</Button>
      </DialogFooter>
    </form>
  )
}
