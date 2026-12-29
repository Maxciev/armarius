// The user's own goals, each a line and a bar: on the home page and on "My reading". One met is said
// kindly, once; one that is not says how far it is, and nothing more.

import { useTranslation } from "react-i18next";
import { GOALS, kindly, type Goals, type GoalsNow } from "../readingLife";

export function GoalLines({ goals, now }: { goals: Goals; now: GoalsNow | null }) {
  const { t, i18n } = useTranslation();
  const number = new Intl.NumberFormat(i18n.language);
  const set = GOALS.filter(({ goal }) => goals[goal]);
  if (!set.length || !now) return null;
  return (
    <ul className="goal-lines">
      {set.map(({ kind, goal, now: where }) => {
        const [wanted, done] = [goals[goal]!, now[where]];
        const met = done >= wanted;
        return (
          <li key={kind} data-met={met || undefined}>
            <span>{t(`readingLife.of${kind}`, { done: number.format(done), goal: number.format(wanted) })}</span>
            <span className="goal-bar" aria-hidden="true">
              <span style={{ width: `${Math.min(100, (done / wanted) * 100)}%` }} />
            </span>
            {met && kindly(kind, wanted) ? (
              <strong className="goal-met" role="status">
                {t(`readingLife.met${kind}`, { goal: number.format(wanted) })}
              </strong>
            ) : null}
          </li>
        );
      })}
    </ul>
  );
}
