//! Default Grasshopper item matching within one flat branch.
//! A scalar broadcasts; a shorter list repeats its last item. A required
//! empty list contains no item to repeat and yields zero matched rows.
#[derive(Debug)]
pub enum Column<T> {
    Scalar(T),
    List(Vec<T>),
}

impl<T: Copy> Column<T> {
    pub fn len(&self) -> usize {
        match self {
            Self::Scalar(_) => 1,
            Self::List(values) => values.len(),
        }
    }

    pub fn is_list(&self) -> bool {
        matches!(self, Self::List(_))
    }

    pub fn item(&self, index: usize) -> Option<T> {
        match self {
            Self::Scalar(value) => Some(*value),
            Self::List(values) => values.get(index).or_else(|| values.last()).copied(),
        }
    }
}

pub fn longest<const N: usize>(lengths: [usize; N]) -> usize {
    if lengths.contains(&0) {
        0
    } else {
        lengths.into_iter().max().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actual_stock_fixture_matches_by_index_and_repeats_the_last_value() {
        let (x, y, z) = (
            Column::List(vec![1., 2.]),
            Column::List(vec![10., 20., 30.]),
            Column::List(vec![0.2, 0.4, 0.6, 0.8, 1.]),
        );
        let matched: Vec<_> = (0..longest([x.len(), y.len(), z.len()]))
            .map(|i| (x.item(i).unwrap(), y.item(i).unwrap(), z.item(i).unwrap()))
            .collect();
        assert_eq!(matched, [(1.,10.,0.2),(2.,20.,0.4),(2.,30.,0.6),(2.,30.,0.8),(2.,30.,1.)]);
    }

    #[test]
    fn scalar_and_singleton_produce_the_same_rows_but_keep_shape_identity() {
        let a = Column::Scalar(5.0);
        let b = Column::List(vec![5.0]);
        assert!(!a.is_list() && b.is_list());
        assert_eq!(a.item(30), b.item(30));
        assert_eq!(longest([a.len(), b.len(), 3]), 3);
    }

    #[test]
    fn empty_required_column_does_not_supply_zero_or_a_default_item() {
        let empty = Column::<i64>::List(Vec::new());
        assert_eq!(longest([4, empty.len(), 1]), 0);
        assert_eq!(empty.item(0), None);
    }
}
