export const regressedLabel = (issue: { regressed: boolean; regressed_in: string | null }): string | null => {
  if (!issue.regressed) return null
  return issue.regressed_in ? `Regressed in ${issue.regressed_in}` : 'Regressed'
}
