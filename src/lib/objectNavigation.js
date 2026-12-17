import { computed, onBeforeUnmount, ref, watch } from 'vue';
import { useRoute, useRouter } from 'vue-router';

// Selection lives in the URL so search, history and direct links stay in sync.
export function useObjectNavigation(items, openCreate) {
  const route = useRoute();
  const router = useRouter();
  const media = window.matchMedia('(min-width: 901px)');
  const wide = ref(media.matches);
  const onResize = () => { wide.value = media.matches; };
  media.addEventListener('change', onResize);
  onBeforeUnmount(() => media.removeEventListener('change', onResize));
  const selectedId = computed({
    get: () => typeof route.query.id === 'string' ? route.query.id : wide.value ? items.value[0]?.id || null : null,
    set: (id) => {
      if (id === route.query.id) return;
      const query = { ...route.query };
      if (id) query.id = id; else delete query.id;
      router.push({ query });
    },
  });
  watch(items, list => {
    if (route.query.id && !list.some(item => item.id === route.query.id)) {
      const query = { ...route.query }; delete query.id;
      router.replace({ query });
    }
  });
  watch(() => route.query.create, value => {
    if (value === '1') {
      openCreate();
      const query = { ...route.query }; delete query.create;
      router.replace({ query });
    }
  }, { immediate: true });
  return { selectedId, backToList: () => { selectedId.value = null; } };
}
